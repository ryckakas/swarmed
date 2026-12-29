package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.consumeEach
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/**
 * What the user typed on the page of one host and has not sent: handed over by that page as it
 * changes, given to the next one, and kept on the [disk] in between, since Android ends an app that is in
 * the background whenever it likes.
 *
 * - **It is there before a page is:** [HostUi] loads it before the versions, so the app's first word to
 *   a page never waits for the disk.
 * - **Only the page that said hello last may change it** ([Hand]), and only as long as the app has heard
 *   all that it said ([Hand.missed]).
 * - **The disk is written seldom while somebody types,** as a page hands over a change several times a
 *   second: the first change at once, and then the last state every [PAUSE]. Nothing waits for that
 *   where it matters: once something is gone, before a press, before Android's photo chooser opens, as
 *   the app leaves the front and as another host is shown ([isInUse]).
 * - **One write waits at most, whoever asks for it** ([asks]): it takes what there is once it has its
 *   turn. So a page that changes something without end does no more to the phone than that.
 * - **A press waits for the disk** ([settles]). A page marks a text as being sent before it presses, so
 *   one that is found without a mark was never sent.
 * - **It goes with its host.** Nothing is written once the host was [letGo], since it may be paired anew
 *   by then.
 * - **Nothing of it is in a log,** not even how much there is.
 */
internal class KeptDrafts(
    val disk: DraftsDisk,
    /** Where the disk is written. */
    private val scope: CoroutineScope,
    /** The time, in milliseconds since 1970. */
    private val clock: () -> Long,
) {
    /** Held while [now], [heldBack] or [waiting] is changed, and never while the disk is written. */
    private val changing = Any()

    /** What there is, by its place. */
    @Volatile
    private var now = emptyMap<String, Draft>()

    /** Whether the user may be typing on the page. */
    private var isTypedOn = false

    /** The write that has not had its turn. */
    private var waiting: Write? = null

    /** That something changed which can wait until the [pause] is over. */
    private val soon = Channel<Unit>(Channel.CONFLATED)

    /** What follows the last write. */
    @Volatile
    private var pause: Job? = null

    /** The presses that wait for the disk go on in their order. */
    private val presses = Mutex()

    @Volatile
    private var hand: Hand? = null

    @Volatile
    private var isWithheld = false

    /** Where there is something that the last page was not given, and has said nothing of since. */
    private var heldBack = emptySet<String>()
    private val holds = MutableStateFlow(false)

    /**
     * Whether something is kept that the page would show and was not given, until the user
     * [knowsHeldBack]. Of a page that does not show what is kept anyway it is not said.
     */
    val isHeldBack: StateFlow<Boolean> = holds.asStateFlow()

    /**
     * Whether the last page takes care of what is typed in it: it has said that it hands over each
     * change. So nothing is lost with it.
     */
    val isInHand: Boolean get() = hand?.takesCare == true

    private val unheard = MutableStateFlow(false)

    /**
     * Whether nothing is kept of what is typed on the page that is there, since the app has not heard all
     * that it said. It is so until the next page, or until the user [knowsUnheard].
     */
    val isUnheard: StateFlow<Boolean> = unheard.asStateFlow()

    init {
        scope.launch {
            soon.consumeEach {
                rests()
                asks().join()
            }
        }
    }

    /** What one page has of all this, from its hello to that of the next one. */
    inner class Hand internal constructor(
        /** What the page is given. */
        val given: List<Draft>,
    ) {
        @Volatile
        internal var takesCare = false
            private set

        /** The page has taken over what it was given, and hands over each change from now on. */
        fun takesOver() {
            takesCare = true
            synchronized(changing) { holdsBack(heldBack) }
        }

        /**
         * Something that the page said never came here. It may have been that a text is being sent, or is
         * gone, and the page does not say it again: a text that the next page takes for unsent would be
         * sent twice. So all that there is goes, and the page is not listened to any more.
         */
        fun missed() {
            if (hand === this) startsOver()
        }

        /** What there is at this [place] from now on, or null for nothing. */
        fun has(
            place: String,
            text: String?,
        ) {
            if (hand === this) change(place, text)
        }
    }

    /** A page has said hello, and those before it are not listened to any more. */
    fun meets(): Hand {
        val isNotGiven = isWithheld
        isWithheld = false
        unheard.value = false
        synchronized(changing) {
            val next = Hand(if (isNotGiven) emptyList() else now.values.toList())
            hand = next
            holdsBack(if (isNotGiven) now.keys else emptySet())
            return next
        }
    }

    /**
     * The next page is given nothing, since one that was given all this never came to be seen. What there
     * is stays, for the page after that, and the user is told ([isHeldBack]).
     */
    fun withholds() {
        isWithheld = true
    }

    /** The user has read that something is held back. */
    fun knowsHeldBack() = synchronized(changing) { holdsBack(emptySet()) }

    private fun holdsBack(places: Set<String>) {
        heldBack = places
        holds.value = isInHand && places.isNotEmpty()
    }

    /**
     * Finds what an earlier start of the app left, but for what is too old. It reads the disk, and comes
     * before any page.
     */
    fun load() {
        val at = clock()
        now =
            disk
                .load()
                .filterValues { !DraftsFile.isTooOld(it.changedAt, at) }
                .mapValues { (_, draft) -> draft.notAfter(at) }
        write(Write(forPress = false))
    }

    /**
     * Whether the user may be [typing] on the page: it is the one that is shown, and they have the app
     * before them. Once that is over the disk gets every change at once, since Android may end the app,
     * and what a page says last often comes only then.
     */
    fun isInUse(typing: Boolean) {
        synchronized(changing) { isTypedOn = typing }
        if (!typing) writesNow()
    }

    /** Has the disk get what there is without a pause. It returns at once. */
    fun writesNow() {
        asks()
    }

    /**
     * Returns once the disk has all that the page has said until now, or can have nothing of it: then
     * there is no file. With nothing to write it does not wait.
     *
     * It waits [LONGEST_WAIT] at most, as the user has pressed something and wants it done. **There alone
     * a text may be sent while the disk still has it without the page's mark:** if the app is ended
     * before the disk goes on, the next page takes that text for unsent.
     */
    suspend fun settles() {
        // Begun whatever becomes of the wait, so that no text stays without its mark once the disk goes on.
        val writes = if (disk.has(now)) null else asks(forPress = true)
        withTimeoutOrNull(LONGEST_WAIT) { presses.withLock { writes?.join() } }
    }

    /** Nothing is written any more from now on, whatever a page still says. It waits for the disk. */
    fun letGo() {
        disk.letGo()
        isGone()
    }

    private fun change(
        place: String,
        text: String?,
    ) {
        val canWait =
            synchronized(changing) {
                if (place in heldBack) holdsBack(heldBack - place)
                val before = now[place]
                val others = now.values.filter { it !== before }
                val next = text?.takeIf { Draft.fits(place, it, others) }
                if (next == before?.text) return
                val at = clock()
                now =
                    if (next == null) {
                        now - place
                    } else {
                        now + (place to (before?.changed(next, at) ?: Draft(place, next, at)))
                    }
                isTypedOn && next != null
            }
        if (canWait) soon.trySend(Unit) else writesNow()
    }

    /** The user has read that nothing is kept of what is typed on this page. */
    fun knowsUnheard() {
        unheard.value = false
    }

    private fun startsOver() {
        isGone()
        unheard.value = true
        writesNow()
    }

    private fun isGone() =
        synchronized(changing) {
            hand = null
            now = emptyMap()
            holdsBack(emptySet())
        }

    /** Returns once [PAUSE] is over since the last write, whatever that was for. */
    private suspend fun rests() {
        do {
            val last = pause
            last?.join()
        } while (last !== pause)
    }

    /** The write that waits, or a new one. Once it is over the disk was asked for what there is by now. */
    private fun asks(forPress: Boolean = false): Job =
        synchronized(changing) {
            val before = waiting
            if (before != null) {
                before.forPress = before.forPress || forPress
                return before.job
            }
            val next = Write(forPress)
            waiting = next
            next.job = scope.launch { write(next) }
            next.job
        }

    private fun write(one: Write) =
        disk.write(wants = { hasTurn(one) }) { pause = scope.launch { delay(PAUSE) } }

    /** What comes from now on is for the next one. */
    private fun hasTurn(one: Write): DraftsDisk.Wanted =
        synchronized(changing) {
            if (waiting === one) waiting = null
            DraftsDisk.Wanted(now, one.forPress)
        }

    /** One write, from when it is asked for. */
    private class Write(
        /** Whether a press waits for it. */
        var forPress: Boolean,
    ) {
        lateinit var job: Job
    }

    companion object {
        /** Between two writes while somebody types. */
        val PAUSE = 2.seconds

        /** How long a press waits for the disk. */
        val LONGEST_WAIT = 5.seconds
    }
}
