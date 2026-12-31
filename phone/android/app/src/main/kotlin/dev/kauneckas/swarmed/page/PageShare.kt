package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.share.Share
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * What the page of one host and the app have to say to each other about what another app shared.
 *
 * - **A page hears that something waits only while the user sees it,** with the app open. It is told of what
 *   kind that is, and nothing of what is in it.
 * - **It gets what is in it once the user chose where it goes,** and is not told of another meanwhile. The
 *   share is deleted when the page says that all of it is there, and the phone's disk has the text of that.
 * - **It gets nothing while the user does not see it,** or the app is locked: no text, and no image that it
 *   asks for or that is just being drawn. Those are gone for good then, and the user has to choose anew. Nor
 *   can it have a share dropped then.
 * - **A page that knows nothing of shares hears nothing.** It is one of an older host, whose first word on its
 *   layers comes without a word on shares: then the app says what helps ([knows]).
 * - **The page of another host than the one that is shown has no share,** and what it says of one counts for
 *   nothing.
 */
internal class PageShare(
    private val shares: Shares,
    private val isSeen: StateFlow<Boolean>,
    /** Whether another host is shown. */
    private val waits: StateFlow<Boolean>,
    /** Returns once the phone's disk has what the page said until now of what is typed there. */
    private val settles: suspend () -> Unit,
) {
    /** That the user is to be asked where the [share] goes. */
    private data class Wish(
        val share: Long,
        /** How often they pressed for that until now. */
        val presses: Int,
    )

    /** All that says whether the page hears of a share now. */
    private class Stands(
        val first: Share?,
        val isSeen: Boolean,
        val waits: Boolean,
        val wish: Wish?,
    )

    private val known = MutableStateFlow<Boolean?>(null)
    private val presses = MutableStateFlow(0)
    private val sees =
        combine(isSeen, shares.inUse, waits) { isSeen, inUse, waits -> isSeen && inUse && !waits }
            .distinctUntilChanged()

    /** The same at this very moment, which [sees] says a little later. */
    private val seesNow get() = isSeen.value && shares.inUse.value && !waits.value

    /** What the user answered on this page last. Whatever they do there, it is not asked by itself again. */
    private var answered: Wish? = null
    private var hand: Hand? = null

    /** Whether the page that is there knows what to do with a share, or null as long as it has not said. */
    val knows: StateFlow<Boolean?> = known.asStateFlow()

    /** The user wants to choose where the share goes. */
    fun asks() = presses.update { it + 1 }

    /** A page has said hello. [words] are its own, and [scope] ends with it, unlike [app]. */
    fun meets(
        words: ShareWords,
        app: CoroutineScope,
        scope: CoroutineScope,
        post: (String) -> Unit,
    ): Hand {
        known.value = null
        return Hand(words, app, scope, post).also { hand = it }
    }

    /** What one page has of all this, from its hello to its end. It is for the bridge's own thread. */
    inner class Hand(
        private val words: ShareWords,
        private val app: CoroutineScope,
        private val scope: CoroutineScope,
        private val post: (String) -> Unit,
    ) {
        /** What the page was told last, until that is over. */
        private var told: Wish? = null
        private var taking: Job? = null

        /** Has the page hear of each share that waits, until this is cancelled. */
        suspend fun tells() =
            combine(
                shares.waiting,
                sees,
                waits,
                presses,
                known,
            ) { waiting, sees, waits, presses, knows ->
                val first = waiting.first
                val wish = first?.takeIf { knows == true }?.let { Wish(it.number, presses) }
                Stands(first, sees, waits, wish)
            }.collect(::hears)

        private fun hears(now: Stands) {
            val its = told
            if (!now.isSeen) words.goes()
            if (its != null && (now.waits || now.first?.number != its.share)) {
                isOver(its)
                shares.placing.isOff(its.share)
                post(SaysOfShares.gone(its.share))
            }
            val isNew = now.wish != null && now.wish != told && now.wish != answered
            if (isNew && now.isSeen && taking == null) {
                told = now.wish
                now.first?.let { post(SaysOfShares.waits(it)) }
            }
        }

        fun takes(says: PageSays.OfShares) {
            when (says) {
                is PageSays.KnowsShares -> if (known.value == null) known.value = true
                is PageSays.OfAShare -> takes(says)
            }
        }

        /** The page has drawn its screens, and would have said by now that it knows shares. */
        fun isDrawn() {
            if (known.value == null) known.value = false
        }

        private fun takes(says: PageSays.OfAShare) {
            val its = told?.takeIf { it.share == says.share }
            if (its == null) {
                // It would wait for the rest for good.
                if (says is PageSays.ShareTake) post(SaysOfShares.gone(says.share))
                return
            }
            if (says is PageSays.ShareTake) {
                gives(says.share)
            } else {
                val isGiven = shares.placing.now.value == says.share
                answered = its
                isOver(its)
                when {
                    says is PageSays.ShareDropped && seesNow -> shares.placing.isDone(says.share)
                    says is PageSays.SharePlaced && isGiven -> isPlaced(says.share)
                    else -> shares.placing.isOff(says.share)
                }
            }
        }

        private fun gives(share: Long) {
            taking?.cancel()
            taking =
                scope.launch {
                    // The user may have locked the phone just after their press.
                    isSeenAgain()
                    // Without any the share is no more, which the page is told as every other time.
                    val content = shares.placing.begins(share) ?: return@launch
                    // Or while it was read, or have dropped it, or gone to another host.
                    isSeenAgain()
                    if (!isTheirs(share)) return@launch
                    val images = words.opens(content.images) { isTheirs(share) }
                    post(SaysOfShares.content(share, content.text, images))
                }
        }

        /** Returns once the user sees the page, with the app open. */
        private suspend fun isSeenAgain() {
            while (!seesNow) sees.first { it }
        }

        /** Whether the page may have what is in this [share] now. */
        private fun isTheirs(share: Long) =
            seesNow &&
                shares.waiting.value.first
                    ?.number == share

        /** This goes on when the page is gone: what it said of the text came before that. */
        private fun isPlaced(share: Long) {
            app.launch {
                settles()
                shares.placing.isDone(share)
            }
        }

        private fun isOver(its: Wish) {
            if (told == its) told = null
            taking?.cancel()
            taking = null
            words.goes()
        }

        /** The page is gone, and nobody knows what it did with what it was given. */
        fun end() {
            told?.let {
                isOver(it)
                shares.placing.isOff(it.share)
            }
            if (hand === this) known.value = null
        }
    }
}
