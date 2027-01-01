package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds

/**
 * The page of one host: what it is loaded from, what answers it, and whether it is to be seen.
 *
 * **It can wait while another host is shown.** It keeps its WebView then, with what was typed there, and
 * has no link: nothing is asked of its host. What it says for the user counts only while they see it.
 */
class HostPage internal constructor(
    first: Shown.OnHost,
    val ui: HostUi,
    bridge: Bridge,
    private val own: OwnScreen = OwnScreen(),
    /** Has the link tried at once. */
    private val tries: () -> Unit = {},
    /** Hears which sessions of the host wait for the user, as long as this one is shown. */
    hearsWaits: (StillWaits) -> Unit = {},
) {
    /** The host as it is called now, over the link that there is now. */
    internal val host = MutableStateFlow(first)
    private val way = bridge.to(host)
    internal val id: HostId = first.host.id
    internal val profile: String = first.host.profile

    private val seen = MutableStateFlow(Sight())
    private val late = MutableStateFlow(false)
    private val away = MutableStateFlow(false)

    /** How long the user has yet to wait for a first link before the app says why there is none. */
    private var left = LONGEST

    /** How many WebViews it is in. */
    private val open = MutableStateFlow(0)
    private val wishes = PageCalls.Wishes(::leave, ::tryAgain)

    /**
     * What the user wants to see here, and what the page says still waits. One whose host is not shown
     * has no link, and knows nothing of what its host sends by now: so what it says does not count.
     */
    internal val notices =
        PageNotices { if (!waits.value) hearsWaits(StillWaits(id, it)) }

    /** Whether the user is to see the page or the app's own screen. While it [waits] it stays as it is. */
    internal val sight: StateFlow<Sight> = seen.asStateFlow()

    /** Whether another host is shown. */
    internal val waits: StateFlow<Boolean> = away.asStateFlow()

    /** Whether the user has seen the page in the WebView that it was in last. */
    private var wasSeen = false

    /**
     * Whether what the user may have typed there goes with that WebView. It does not where the page has
     * the app keep it: the next page has it back.
     */
    internal val losesText: Boolean get() = wasSeen && !ui.drafts.isInHand

    private val eyes = MutableStateFlow(false)

    /** Whether the user sees the page now, which the screen that it is on says. */
    internal var isSeen: Boolean
        get() = eyes.value
        set(value) {
            eyes.value = value
            if (value) wasSeen = true
        }

    /** What the user wants to put here of what other apps shared. */
    internal val share = PageShare(bridge.shares, eyes, waits, ui.drafts::settles)

    /** Whether the page is in no WebView any more, and what they typed there is gone with the last. */
    internal val hasLostText: Boolean get() = losesText && open.value == 0

    /** Whether the app has forgotten the host, so that nobody ever sees the page again. */
    internal var isForgotten = false
        private set

    /** For a WebView that is about to show the page. */
    fun loads(): PageLoads {
        val between = PageCalls.Between(wishes, notices, share)
        return PageLoads(ui::open, way::views) { page, post -> way.page(page, ui, between, post) }
    }

    /** The user asked for the app's own screen on the page. One that is not seen says so for nobody. */
    internal fun leave() {
        if (isSeen && !waits.value) own.opens()
    }

    /** The user pressed "Try again" on the page, which nobody does on one that is not seen. */
    private fun tryAgain() {
        if (isSeen && !waits.value) tries()
    }

    /** Another host is shown from now on. */
    internal fun goesAway() {
        if (waits.value) return
        away.value = true
        notices.forgets()
        host.update { Shown.OnHost(it.host, link = MutableStateFlow(null)) }
    }

    /** The host is forgotten, whichever is shown from now on. */
    internal fun endsForGood() {
        isForgotten = true
        goesAway()
    }

    /** The app shows the host by [now], which may be another link, or the same under another name. */
    internal fun isNow(now: Shown.OnHost) {
        // Its new link has as long as a first one, unless the page stays whatever becomes of that.
        if (waits.value && sight.value.turn != Sight.Turn.Page) {
            left = LONGEST
            late.value = false
            seen.value = Sight(isLoaded = sight.value.isLoaded)
        }
        host.value = now
        away.value = false
    }

    /** Keeps [sight] as [link] and the rest stand, until this is cancelled. */
    internal suspend fun looks(
        link: StateFlow<Standing?>,
        watch: Watch,
    ) = coroutineScope {
        launch { watch.inUse.collectLatest { if (it) staysAWhile() } }
        launch { mayBeTypedOn(watch) }
        combine(link, watch.network, ui.opens, late, own.isOpen, Sight::Known)
            .collect { seen.value = seen.value.next(it) }
    }

    /** Until this is cancelled, as another host is shown. */
    private suspend fun mayBeTypedOn(watch: Watch) {
        try {
            watch.inUse.collect(ui.drafts::isInUse)
        } finally {
            ui.drafts.isInUse(typing = false)
        }
    }

    /** In steps, so that the time that the user is away does not count. */
    private suspend fun staysAWhile() {
        while (left.isPositive()) {
            delay(STEP)
            left -= STEP
        }
        late.value = true
    }

    /** Has [does] open a WebView with the page, and close it. */
    internal suspend fun <T> inView(does: suspend () -> T): T {
        open.update { it + 1 }
        wasSeen = isSeen
        try {
            return does()
        } finally {
            open.update { it - 1 }
        }
    }

    /** Returns once it is in no WebView any more. */
    internal suspend fun isClosed() {
        open.first { it == 0 }
    }

    internal companion object {
        /** After this long without a first link the app's own screen says what is known by then. */
        val LONGEST = 10.seconds
        private val STEP = 1.seconds
    }
}
