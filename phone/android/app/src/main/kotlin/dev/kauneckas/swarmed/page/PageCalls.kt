package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.NoLink
import dev.kauneckas.swarmed.hosts.Shown
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart.UNDISPATCHED
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicLong

/**
 * One page and the app around it: what the page asks of the host, and what the app and the page say to
 * each other. [Bridge.ToHost.page] makes one for each page.
 *
 * - **Every call here returns at once and is for any thread.** What it leads to happens on a thread
 *   of the app's, one thing after the other.
 * - **Nothing that a page says breaks the app,** or is ever in its log. What cannot be read is passed
 *   over, and what is too much is refused. Once something was passed over since too much was waiting,
 *   nothing is kept of what is typed on that page ([KeptDrafts.Hand.missed]).
 * - **A page that says hello again is a new one:** all that the one before had goes, but for its
 *   presses, which go on to their end.
 */
class PageCalls internal constructor(
    private val around: Around,
    private val page: ItsUi,
    private val host: StateFlow<Shown.OnHost>,
    private val room: Room,
    /** One thing at a time, and it outlives every page. */
    private val app: CoroutineScope,
    private val post: (String) -> Unit,
) : AutoCloseable {
    private val far = MutableStateFlow<Talks>(Talks.NotYet)
    private val closes = MutableStateFlow(false)
    private val adds = MutableStateFlow(emptyList<String>())
    private val unread = Channel<() -> Unit>(Channel.UNLIMITED)
    private val waiting = AtomicLong()

    /** Held while something is put in the queue. */
    private val hearing = Any()

    /** Whether the last thing in the queue is that something was passed over. */
    private var isPassedOver = false
    private var life: Life? = null

    /** By what the app knows the page's own field for photos. */
    internal val word = FieldWord()

    /** By what the page gets the images of a share. */
    internal val images = ShareWords()

    /** Whether the page and the app understand each other. If not, a screen has to say so. */
    val talks: StateFlow<Talks> = far.asStateFlow()

    /**
     * Whether Back is the page's: it has a layer open that Back closes, and has answered the last
     * [back]. So a page that hangs keeps nobody in the app.
     */
    val takesBack: StateFlow<Boolean> = closes.asStateFlow()

    /**
     * What a newer app would add, in the page's words: a few short lines to be shown as they are, and
     * none if the page misses nothing.
     */
    val newer: StateFlow<List<String>> = adds.asStateFlow()

    // The last of all, since it uses the others at once.
    init {
        app.launch {
            for (next in unread) next()
            end()
        }
    }

    /** The page says [text]. It is only taken here, and read later. */
    fun hears(text: String) {
        val weight = weight(text)
        synchronized(hearing) {
            val fits = waiting.addAndGet(weight) <= around.mostWaiting
            if (fits) {
                unread.trySend {
                    waiting.addAndGet(-weight)
                    readPage(text)?.let(::takes)
                }
            } else {
                waiting.addAndGet(-weight)
                // Once for all in a row, or this would be without a bound itself.
                if (!isPassedOver) unread.trySend { life?.drafts?.missed() }
            }
            isPassedOver = !fits
        }
    }

    /**
     * Has the disk get at once what is typed on the page, with all that it has said until now: the user
     * is about to be in another app, and Android may end this one.
     */
    fun keepsNow() {
        unread.trySend(page.drafts::writesNow)
    }

    /** Has the page close its top layer, which it answers with the layers that are open then. */
    fun back() {
        closes.value = false
        app.launch { if (life != null) post(AppSays.BACK) }
    }

    /** Tells the page that the document [view], by its id, does not come into the frame it has for it. */
    internal fun lacks(view: String) {
        app.launch { if (life != null) post(AppSays.viewFailed(view)) }
    }

    /**
     * The page is gone, or its renderer is. What it said before is still read, since a press may be
     * among it. So for a moment there may still come something to post.
     */
    override fun close() {
        unread.close()
    }

    private fun takes(says: PageSays) {
        val now = life
        when {
            says is PageSays.Hello -> begins(says)

            // A page says nothing else until it was answered, nor without a common number.
            now == null -> Unit

            says is PageSays.Layers -> now.hasOpen(says.open)

            says is PageSays.Look -> page.look.keep(says.look)

            says is PageSays.Drafts -> now.drafts.takesOver()

            says is PageSays.Draft -> now.drafts.has(says.place, says.text)

            says is PageSays.Newer -> adds.value = plainLines(says.text)

            says is PageSays.OwnScreen -> page.between.wishes.leaves()

            says is PageSays.Try -> page.between.wishes.tries()

            says is PageSays.Choosing -> post(AppSays.choose(word.next()))

            says is PageSays.Waiting -> page.between.notices.waits(says.sessions)

            says is PageSays.OfShares -> now.share.takes(says)

            says is PageSays.OfAnAsk -> now.asks.takes(says)
        }
    }

    /** Answers at once: neither the link nor the disk is asked for anything. */
    private fun begins(hello: PageSays.Hello) {
        end()
        val picked = picked(hello.speaks)
        val clock = if (around.isIn24Hours()) PhoneClock.Of24 else PhoneClock.Of12
        val app = AppSays.ThisApp(around.appVersion, clock = clock)
        val drafts = page.drafts.meets()
        // One that says nothing more could not take care of what was typed.
        val given = if (picked == null) emptyList() else drafts.given
        val left = AppSays.Left(page.look.now.value, given)
        post(AppSays.hello(picked, app, page.fingerprint, host.value.host, left))
        if (picked != null) life = Life(drafts)
        far.value = if (picked == null) Talks.Apart(older(hello.speaks)) else Talks.Together
    }

    private fun end() {
        life?.end()
        life = null
        word.goes()
        images.goes()
        closes.value = false
        adds.value = emptyList()
    }

    /** From one hello to the next, or to the end of the page. */
    private inner class Life(
        /** What was typed, as this page has it. */
        val drafts: KeptDrafts.Hand,
    ) {
        private val scope =
            CoroutineScope(app.coroutineContext + SupervisorJob(app.coroutineContext.job))
        private val standing = TellsStanding(host, around.network, post)
        val asks = Asks(host, room, scope, Presses(app, page.drafts), standing, post)
        val share = page.between.share.meets(images, app, scope, post)

        init {
            // Undispatched, so that how the link stands follows the hello before anything else does.
            scope.launch(start = UNDISPATCHED) { standing.tells() }
            scope.launch(start = UNDISPATCHED) {
                page.newer.filterNotNull().collect { post(AppSays.ui(it)) }
            }
            scope.launch(start = UNDISPATCHED) {
                page.between.notices.tells { post(AppSays.open(it)) }
            }
            scope.launch(start = UNDISPATCHED) { share.tells() }
            scope.launch(start = UNDISPATCHED) {
                host.collect { if (it.asks === NoLink) asks.linkGone() }
            }
        }

        /** The page's screens are drawn, and so many layers lie open on them. */
        fun hasOpen(layers: Int) {
            closes.value = layers > 0
            share.isDrawn()
        }

        fun end() {
            asks.end()
            share.end()
            scope.cancel()
        }
    }

    /** What each page has from the app and from the phone. */
    internal class Around(
        val appVersion: String,
        val network: StateFlow<Network>,
        /** How much of what a page said may wait to be read: see [PageCalls.mostWaiting]. */
        val mostWaiting: Long,
        /** Whether the phone writes its times in 24 hours now. The user may change that at any time. */
        val isIn24Hours: () -> Boolean,
    )

    /**
     * What a page is told of the files that it was loaded from, [OpenPage.ui] and [OpenPage.newer], and
     * what lies beside them: the look, and what was typed.
     */
    internal class ItsUi(
        val fingerprint: String,
        val newer: StateFlow<String?>,
        val look: KeptLook,
        val drafts: KeptDrafts,
        val between: Between,
    )

    /** What the app and the page have to say to each other for the user, beside what the host is asked. */
    internal class Between(
        val wishes: Wishes,
        val notices: PageNotices,
        val share: PageShare,
    )

    /** What the user may ask of the app itself on the page. Each is called on a thread of the app's. */
    internal class Wishes(
        /** For the app's own screen. */
        val leaves: () -> Unit = {},
        /** To have the link tried at once. */
        val tries: () -> Unit = {},
    )

    internal companion object {
        /** Twice what the largest body has at most, as a page writes it. */
        private const val MOST_WAITING = 32L * 1024 * 1024
        private const val OF_THE_HEAP = 8

        /**
         * How much of what a page said may wait to be read, in UTF-16 units, in an app that Android
         * gives a [heap] of so many bytes. A page that is this far ahead is broken, and what it says
         * beyond is passed over.
         *
         * Android keeps a text of ASCII alone in one byte for each unit, and any other in two. A page
         * sends all pieces of a body at once, so the largest one has to fit. With 128 MB it does,
         * unless nearly every letter of it has to be written as two.
         */
        fun mostWaiting(heap: Long): Long = minOf(heap / OF_THE_HEAP, MOST_WAITING)

        /** What even the shortest message takes. */
        private const val BESIDE_ITS_LETTERS = 64L

        private fun weight(text: String): Long = text.length + BESIDE_ITS_LETTERS
    }
}
