package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Shown
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.StateFlow

/**
 * The way from the app's pages to their hosts, and the only one that a page has.
 *
 * There is one in the app, for as long as it runs: what a page pressed goes on here when the page is
 * gone, and all pages share the [Room] here.
 */
class Bridge(
    private val appVersion: String,
    /** Where messages are read and written, which can take a while for a large one. */
    beside: CoroutineDispatcher = Dispatchers.Default,
) {
    private val room = Room()
    private val scope = CoroutineScope(SupervisorJob() + beside.limitedParallelism(1))

    /**
     * What stands behind a page that is about to be loaded from [page]. Close the one before first.
     *
     * [host] is always the same host, however it is called and over whichever link, and [look] is what
     * the phone keeps for its pages. [post] gives the page a text. It is called on a thread of the
     * app's, never by two at once, and must neither wait nor change the order: WebView takes a message
     * on Android's main thread alone, so it hands each one over to that. It is not called before the
     * page has said hello.
     */
    internal fun page(
        host: StateFlow<Shown.OnHost>,
        page: OpenPage,
        look: KeptLook,
        post: (String) -> Unit,
    ): PageCalls = page(host, PageCalls.ItsUi(page.ui, page.newer, look), post)

    internal fun page(
        host: StateFlow<Shown.OnHost>,
        ui: PageCalls.ItsUi,
        post: (String) -> Unit,
    ): PageCalls = PageCalls(appVersion, ui, host, room, scope, post)
}
