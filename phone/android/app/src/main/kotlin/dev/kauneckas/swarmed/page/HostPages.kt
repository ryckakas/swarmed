package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Which host's page the app has to show, if any, and what keeps the page's files as new as the host's.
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
    /** On Android's main thread. */
    private val scope: CoroutineScope,
) {
    private val shows = MutableStateFlow<HostPage?>(null)

    /** The host that was followed last, also while its page is not to be seen. */
    private var page: HostPage? = null

    /** The page to be seen, or null where the app's own screens are. */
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
        files.keepOnly(hosts.paired())
        val left = hosts.profilesLeft.names()
        // WebView takes a while to load, and only this would load it here.
        if (left.isNotEmpty()) hosts.profilesLeft.areGone(web.delete(left))
    }

    private suspend fun follow(now: Shown.OnHost) {
        page?.takeIf { it.isOver(now.host) }?.let { forget(it) }
        if (now.host.stands == Stands.NotPaired) {
            shows.value = null
            return
        }
        coroutineScope {
            val page = pageOf(now)
            launch {
                page.ui.follow(now.link) { path -> now.asks.ask(Request.file(path)) }
            }
            now.link.collect { standing ->
                shows.value = page.takeIf { standing.showsPage(before = shows.value === page) }
            }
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
        same?.host?.value = now
        return same ?: HostPage(now, files.of(now.host.id), bridge).also { page = it }
    }
}

/** The page of one host: what it is loaded from, and what answers it. */
class HostPage internal constructor(
    first: Shown.OnHost,
    val ui: HostUi,
    private val bridge: Bridge,
) {
    /** The host as it is called now, over the link that there is now. */
    internal val host = MutableStateFlow(first)
    internal val id: HostId = first.host.id
    internal val profile: String = first.host.profile

    /** How many WebViews it is in. */
    private val open = MutableStateFlow(0)

    /** For a WebView that is about to show the page. */
    fun loads() = PageLoads(ui::open) { page, post -> bridge.page(host, page, post) }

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
        now.id == id && (now.stands == Stands.NotPaired || now.profile != profile)
}

/**
 * Whether the host's page is to be seen, now that the link to it stands like this: from the first time
 * that the link is up, and until the phone tries no more. [before] is what this said last of the same
 * host.
 *
 * Until then the app's own screen is there, with the way to pair again, which the page does not have.
 */
internal fun Standing?.showsPage(before: Boolean): Boolean =
    when (this) {
        is Standing.Up -> true
        is Standing.Over, is Broke -> false
        null, is Standing.Reaching, is Standing.Stopped -> before
    }
