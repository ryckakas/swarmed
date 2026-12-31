package dev.kauneckas.swarmed.share

import android.net.Uri
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * What other apps shared, from when it comes until it is placed or dropped. There is one in the app, and all
 * of it is for Android's main thread.
 *
 * - **A share comes in at once,** also while the app is locked: the right to read what is in it ends with the
 *   screen that it came to ([ShareReceived]). Nothing is said of it before the app is open.
 * - **Any app can start one, as often as it likes and without the user.** So one is read at a time, and a
 *   newer one ends that. One is kept, and one newcomer beside it, which a newer newcomer takes the place of.
 *   Nothing that comes ever takes the place of the first: only the user has it do so ([replaces]).
 *   What becomes of the others is told ([Arriving]).
 * - **What the user presses is about one share,** by its number. If another has taken its place by then,
 *   nothing happens, and the screen asks about that one.
 * - **It is deleted once a page has all of it where the user wanted it** ([placing]), or once they drop it.
 * - **It belongs to no host,** and stays whichever of them is unpaired.
 */
internal class Shares(
    private val disk: SharesDisk,
    images: ImageReads,
    /** Where the disk is read and written. */
    private val beside: CoroutineDispatcher,
    private val scope: CoroutineScope,
    /** Whether the user has the app before them, and it is open. */
    val inUse: StateFlow<Boolean>,
    private val draws: ImageDraws = ImageDraws(),
) {
    /** What another app gave: what is not there it did not give, or it cannot be read. */
    class Came(
        val text: String?,
        val images: List<Uri>,
    )

    /** What the phone keeps. */
    class Waiting(
        /** The share that waits to be placed. */
        val first: Share? = null,
        /** The one that came after it, and would take its place. */
        val next: Share? = null,
    )

    /** Which of the app's own screens about a share is open. */
    val desk = ShareDesk()

    /** What a page has to do with the share that waits. */
    val placing = Placing(scope, ::opens, ::drops)

    /** Held while the disk is asked for something, so that one thing follows the other. */
    private val one = Mutex()
    private var isLoaded = false
    private var unread = emptyList<Long>()
    private val there = MutableStateFlow(Waiting())
    private val gone = MutableStateFlow(false)
    private val arriving =
        Arriving(
            images,
            beside,
            scope,
            begins = {
                one.withLock { loads() }
                withContext(beside) { disk.begins() }
            },
            ::keeps,
        )

    /** Nothing before the app was open, or before something has come. */
    val waiting: StateFlow<Waiting> = there.asStateFlow()

    /** What the user has to know of the share that came last. */
    val said: StateFlow<Said?> = arriving.said

    /**
     * Whether there is one that cannot be read any more. It stays on the disk until the user [knowsLost],
     * since the Keystore can fail for a moment: the next start may read it.
     */
    val isLost: StateFlow<Boolean> = gone.asStateFlow()

    init {
        scope.launch {
            inUse.first { it }
            one.withLock { loads() }
        }
    }

    /**
     * Takes in what another app shared, until this is cancelled or a newer one comes. By the end of it
     * nothing of that app is needed any more.
     */
    fun comes(came: Came): Job = arriving.comes(came)

    /** Once begun this goes on to its end. */
    private suspend fun keeps(read: Arriving.Read): Missed? =
        withContext(NonCancellable) {
            one.withLock {
                // Only here is it known which newcomer this one takes the place of, if any.
                val missed = read.missed.copy(hasOthers = there.value.next != null)
                val kept =
                    withContext(beside) { read.share.isKept(read.text, read.images, missed) }
                kept?.let { stays(it) }
                kept?.missed
            }
        }

    private suspend fun stays(kept: Share) {
        val before = there.value
        there.value = Waiting(before.first ?: kept, kept.takeIf { before.first != null })
        if (before.next != null) deletes(before.next)
    }

    /** The user wants the newcomer with this [number] in place of the one that waits. */
    fun replaces(number: Long) {
        val now = there.value
        if (now.next?.number == number) now.first?.let { drops(it.number) }
    }

    /** The user does not want the one with this [number], be it the first or the newcomer. */
    fun drops(number: Long) {
        val now = there.value
        val left = listOfNotNull(now.first, now.next).partition { it.number != number }
        val (stay, goes) = left
        there.value = Waiting(stay.firstOrNull(), stay.drop(1).firstOrNull())
        scope.launch { one.withLock { goes.forEach { deletes(it) } } }
    }

    /** The user has read what is [said]. */
    fun knows() = arriving.knows()

    /** The user has read that one [isLost]. */
    fun knowsLost() {
        gone.value = false
        scope.launch {
            one.withLock {
                withContext(beside) { unread.forEach(disk::deletes) }
                unread = emptyList()
            }
        }
    }

    /**
     * What is in the first one, if that has this [number]. If it cannot be read it is lost, which the user
     * is told.
     */
    private suspend fun opens(number: Long): Placing.Content? =
        one.withLock {
            val first = there.value.first?.takeIf { it.number == number }
            val given = first?.let { withContext(beside) { disk.gives(number) } }
            // The user may have dropped it while it was read.
            val isStill = first != null && there.value.first === first
            when {
                !isStill -> {
                    null
                }

                given == null -> {
                    isLost(number)
                    null
                }

                else -> {
                    there.value = Waiting(first.isNowGiven(), there.value.next)
                    val images = given.images.map { SharedImage { draws.draws(it) } }
                    Placing.Content(given.text, images)
                }
            }
        }

    private fun isLost(number: Long) {
        there.value = Waiting(there.value.next)
        unread += number
        gone.value = true
    }

    private suspend fun deletes(share: Share) =
        withContext(NonCancellable + beside) { disk.deletes(share.number) }

    private suspend fun loads() {
        if (isLoaded) return
        val found = withContext(beside) { disk.found() }
        isLoaded = true
        unread = found.unread
        gone.value = unread.isNotEmpty()
        there.value = Waiting(found.shares.firstOrNull(), found.shares.drop(1).firstOrNull())
    }
}
