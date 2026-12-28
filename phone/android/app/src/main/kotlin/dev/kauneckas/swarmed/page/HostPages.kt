package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/**
 * Which host's page the app has to show, if any, and what keeps the page's files as new as the host's.
 *
 * There is one in the app, for as long as it runs: how things stand is no screen's, which may come
 * and go.
 */
class HostPages(
    private val hosts: Hosts,
    private val files: PageFiles,
    private val bridge: Bridge,
    scope: CoroutineScope,
) {
    private val shows = MutableStateFlow<HostPage?>(null)

    /** The host that was followed last, also while its page is not to be seen. */
    private var page: HostPage? = null

    /** The page to be seen, or null where the app's own screens are. */
    val shown: StateFlow<HostPage?> = shows.asStateFlow()

    init {
        scope.launch { files.keepOnly(hosts.all()) }
        scope.launch {
            hosts.shown.collectLatest { now ->
                if (now is Shown.OnHost) follow(now) else shows.value = null
            }
        }
    }

    private suspend fun follow(now: Shown.OnHost) {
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

    /** For a WebView that is about to show the page. */
    fun loads() = PageLoads(ui::open) { page, post -> bridge.page(host, page, ui.look, post) }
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
