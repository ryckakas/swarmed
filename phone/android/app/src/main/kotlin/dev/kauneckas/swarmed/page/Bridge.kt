package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.copiesOneByOne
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
    appVersion: String,
    /** What Android says of the phone's network. */
    network: StateFlow<Network>,
    /** Where messages are read and written, which can take a while for a large one. */
    beside: CoroutineDispatcher = Dispatchers.Default,
    /** How much memory Android gives the app, in bytes. */
    heap: Long = Runtime.getRuntime().maxMemory(),
    /** Where the link copies what came, one at a time. */
    copies: CoroutineDispatcher = copiesOneByOne,
) {
    private val around = PageCalls.Around(appVersion, network, PageCalls.mostWaiting(heap))
    private val room = Room(Room.mostHeld(heap), copies)
    private val scope = CoroutineScope(SupervisorJob() + beside.limitedParallelism(1))

    /**
     * What stands behind a page that is about to be loaded from [page]. Close the one before first.
     *
     * [host] is always the same host, however it is called and over whichever link, and [look] is what
     * the phone keeps for its pages. The page calls [leaves] when the user asks there for the app's own
     * screen. [post] gives the page a text. Both are called on a thread of the app's, never by two at
     * once, and must neither wait nor change the order: WebView takes a message on Android's main
     * thread alone, so [post] hands each one over to that. It is not called before the page has said
     * hello.
     */
    internal fun page(
        host: StateFlow<Shown.OnHost>,
        page: OpenPage,
        look: KeptLook,
        leaves: () -> Unit,
        post: (String) -> Unit,
    ): PageCalls = page(host, PageCalls.ItsUi(page.ui, page.newer, look, leaves), post)

    internal fun page(
        host: StateFlow<Shown.OnHost>,
        ui: PageCalls.ItsUi,
        post: (String) -> Unit,
    ): PageCalls = PageCalls(around, ui, host, room, scope, post)
}
