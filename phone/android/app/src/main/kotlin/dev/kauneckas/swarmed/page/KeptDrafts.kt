package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope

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
 *   second: the first change at once, and then the last state every two seconds ([DraftsWrites]).
 *   Nothing waits for that where it matters: once something is gone, before a press, before Android's
 *   photo chooser opens, as the app leaves the front and as another host is shown ([isInUse]).
 * - **A press waits for the disk** ([settles]). A page marks a text as being sent before it presses, so
 *   one that is found without a mark was never sent.
 * - **It goes with its host.** Nothing is written once the host was [letGo], since it may be paired anew
 *   by then.
 * - **Nothing of it is in a log,** not even how much there is.
 */
internal class KeptDrafts(
    val disk: DraftsDisk,
    /** Where the disk is written. */
    scope: CoroutineScope,
    /** The time, in milliseconds since 1970. */
    private val clock: () -> Long,
) {
    /** What the user has to know of the page that said hello last. */
    val onPage = DraftsOnPage()

    /** Held while [now] is changed. */
    private val changing = Any()

    /** What there is, by its place. */
    @Volatile
    private var now = emptyMap<String, Draft>()

    /** Whether the user may be typing on the page. */
    private var isTypedOn = false

    @Volatile
    private var hand: Hand? = null

    @Volatile
    private var isWithheld = false

    /** Whether the last page takes care of what is typed in it, so that nothing is lost with it. */
    val isInHand: Boolean get() = onPage.isInHand

    private val writes = DraftsWrites(disk, scope) { now }

    /** What one page has of all this, from its hello to that of the next one. */
    inner class Hand internal constructor(
        /** What the page is given. */
        val given: List<Draft>,
    ) {
        /** The page has taken over what it was given, and hands over each change from now on. */
        fun takesOver() {
            if (hand === this) onPage.takesOver()
        }

        /**
         * Something that the page said never came here. It may have been that a text is being sent, or is
         * gone, and the page does not say it again: a text that the next page takes for unsent would be
         * sent twice. So all that there is goes, and the page is not listened to any more.
         */
        fun missed() {
            if (hand !== this) return
            isGone()
            onPage.missed()
            writesNow()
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
        synchronized(changing) {
            val next = Hand(if (isNotGiven) emptyList() else now.values.toList())
            hand = next
            onPage.begins(without = if (isNotGiven) now.keys else emptySet())
            return next
        }
    }

    /**
     * The next page is given nothing, since one that was given all this never came to be seen. What there
     * is stays, for the page after that, and the user is told ([DraftsOnPage.isHeldBack]).
     */
    fun withholds() {
        isWithheld = true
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
        writes.atOnce()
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
        writes.asks()
    }

    /** For a press: the disk has all that the page has said until now ([DraftsWrites.settles]). */
    suspend fun settles() = writes.settles()

    /** Nothing is written any more from now on, whatever a page still says. It waits for the disk. */
    fun letGo() {
        disk.letGo()
        isGone()
        onPage.begins()
    }

    private fun isGone() =
        synchronized(changing) {
            hand = null
            now = emptyMap()
        }

    private fun change(
        place: String,
        text: String?,
    ) {
        val canWait =
            synchronized(changing) {
                onPage.says(place)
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
        if (canWait) writes.soon() else writesNow()
    }
}
