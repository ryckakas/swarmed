package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineScope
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
import kotlinx.coroutines.sync.Mutex
import kotlin.time.Duration.Companion.seconds

/**
 * The page of the host that the app shows, and what keeps the page's files as new as the host's.
 *
 * There is one in the app, for as long as it runs: how things stand is no screen's, which may come
 * and go.
 *
 * **What a forgotten host's page left on the phone goes here:** at once its files and what it kept in
 * WebView, and at the next start the profile that this was in. By then its key is gone already
 * (`KeptHosts`), and what is not done when the app is killed the next start finds and does.
 */
class HostPages(
    private val hosts: Hosts,
    private val files: PageFiles,
    private val web: Web,
    private val bridge: Bridge,
    private val watch: Watch,
    /** On Android's main thread. */
    private val scope: CoroutineScope,
) {
    private val shows = MutableStateFlow<HostPage?>(null)

    /** The host that was followed last, also while the app shows none. */
    private var page: HostPage? = null
    private val trying = Mutex()

    /**
     * What there is of the page of the host that the app shows, or null without a host that the phone
     * is paired with. [HostPage.sight] says whether it is to be seen.
     */
    val shown: StateFlow<HostPage?> = shows.asStateFlow()

    init {
        scope.launch {
            // Before any page: WebView deletes no profile that was used since the start.
            finishForgetting()
            hosts.shown.collectLatest { now ->
                if (now is Shown.OnHost) follow(now) else shows.value = null
            }
        }
    }

    private suspend fun finishForgetting() {
        hosts.namesInUse()?.let { files.keepOnly(it) }
        val left = hosts.profilesLeft.names()
        // WebView takes a while to load, and only this would load it here.
        if (left.isNotEmpty()) hosts.profilesLeft.areGone(web.delete(left))
    }

    private suspend fun follow(now: Shown.OnHost) {
        page?.takeIf { it.isOver(now.host) }?.let { forget(it) }
        if (now.host.stands != Stands.Paired) {
            shows.value = null
            return
        }
        coroutineScope {
            val page = pageOf(now)
            shows.value = page
            launch {
                page.ui.follow(now.link) { path, atMost ->
                    now.asks.ask(Request.file(path).atMost(atMost))
                }
            }
            page.looks(now.link, watch)
        }
    }

    private suspend fun forget(old: HostPage) {
        shows.value = null
        files.forget(old.id)
        page = null
        // A page that is still open would keep something again. Its screen closes it, which may take
        // until the user has the app before them. Nothing here waits for that.
        scope.launch {
            old.isClosed()
            web.empty(old.profile)
        }
    }

    private fun pageOf(now: Shown.OnHost): HostPage {
        val same = page?.takeIf { it.id == now.host.id }
        same?.isNow(now)
        return same ?: HostPage(now, files.of(now.host.id), bridge, ::tries).also { page = it }
    }

    /**
     * Tries as the button on the app's own screen does: one at a time, each for a moment at least. So a
     * page that says it again and again has the app try no more often than a user could.
     */
    private fun tries() {
        scope.launch {
            if (!trying.tryLock()) return@launch
            try {
                hosts.tryAgain()
                delay(A_MOMENT)
            } finally {
                trying.unlock()
            }
        }
    }

    private companion object {
        val A_MOMENT = 1.seconds
    }
}

/** The page of one host: what it is loaded from, what answers it, and whether it is to be seen. */
class HostPage internal constructor(
    first: Shown.OnHost,
    val ui: HostUi,
    private val bridge: Bridge,
    /** Has the link tried at once. */
    private val tries: () -> Unit = {},
) {
    /** The host as it is called now, over the link that there is now. */
    internal val host = MutableStateFlow(first)
    internal val id: HostId = first.host.id
    internal val profile: String = first.host.profile

    private val seen = MutableStateFlow(Sight())
    private val late = MutableStateFlow(false)
    private val asked = MutableStateFlow(false)

    /** How long the user has yet to wait for a first link before the app says why there is none. */
    private var left = LONGEST

    /** How many WebViews it is in. */
    private val open = MutableStateFlow(0)
    private val wishes = PageCalls.Wishes(::leave, ::tryAgain)

    /** Whether the user is to see the page or the app's own screen. */
    internal val sight: StateFlow<Sight> = seen.asStateFlow()

    /** For a WebView that is about to show the page. */
    fun loads() =
        PageLoads(ui::open) { page, post -> bridge.page(host, page, ui.look, wishes, post) }

    /** The user goes back to the page from the app's own screen. */
    fun goBack() {
        asked.value = false
    }

    /** The user asked for the app's own screen on the page. One that is not seen says so for nobody. */
    internal fun leave() {
        if (sight.value.isPage) asked.value = true
    }

    /** The user pressed "Try again" on the page, which nobody does on one that is not seen. */
    private fun tryAgain() {
        if (sight.value.isPage) tries()
    }

    /** The app shows the host by [now], which may be another link, or the same under another name. */
    internal fun isNow(now: Shown.OnHost) {
        // Whoever has just paired anew is done with the app's own screen.
        if (now.host.pairing != host.value.host.pairing) goBack()
        host.value = now
    }

    /** Keeps [sight] as [link] and the rest stand, until this is cancelled. */
    internal suspend fun looks(
        link: StateFlow<Standing?>,
        watch: Watch,
    ) = coroutineScope {
        launch { watch.inFront.collectLatest { if (it) waits() } }
        combine(link, watch.network, ui.opens, late, asked, Sight::Known)
            .collect { seen.value = seen.value.next(it) }
    }

    /** In steps, so that the time that the user is away does not count. */
    private suspend fun waits() {
        while (left.isPositive()) {
            delay(STEP)
            left -= STEP
        }
        late.value = true
    }

    /** Has [does] open a WebView with the page, and close it. */
    internal suspend fun <T> inView(does: suspend () -> T): T {
        open.update { it + 1 }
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

    /**
     * Whether it is the page of [now] from before the app forgot that host. It may have been paired
     * anew by now, which another profile shows.
     */
    internal fun isOver(now: KnownHost): Boolean =
        now.id == id && (now.stands != Stands.Paired || now.profile != profile)

    internal companion object {
        /** After this long without a first link the app's own screen says what is known by then. */
        val LONGEST = 10.seconds
        private val STEP = 1.seconds
    }
}
