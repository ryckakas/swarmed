package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.copiesOneByOne
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.StateFlow

/**
 * The way from the app's pages to their hosts, and the only one that a page has.
 *
 * There is one in the app, for as long as it runs: what a page pressed goes on here when the page is
 * gone. All pages share the [Memory] here, and those of one host its [Room].
 */
class Bridge internal constructor(
    appVersion: String,
    /** What Android says of the phone's network. */
    network: StateFlow<Network>,
    /** Whether the phone writes its times in 24 hours, asked for anew with each page. */
    isIn24Hours: () -> Boolean,
    /** What other apps shared, for the page that the user sees. */
    internal val shares: Shares,
    means: Means = Means(),
) {
    /** What the phone gives the app for all this. */
    class Means(
        /** Where messages are read and written, which can take a while for a large one. */
        val beside: CoroutineDispatcher = Dispatchers.Default,
        /** How much memory Android gives the app, in bytes. */
        val heap: Long = Runtime.getRuntime().maxMemory(),
        /** Where the link copies what came, one at a time. */
        val copies: CoroutineDispatcher = copiesOneByOne,
    )

    private val around =
        PageCalls.Around(appVersion, network, PageCalls.mostWaiting(means.heap), isIn24Hours)
    private val memory = Memory(Room.mostHeld(means.heap), means.copies)
    private val scope = CoroutineScope(SupervisorJob() + means.beside.limitedParallelism(1))

    /**
     * The way to this [host], for all that is loaded for it. It is always the same host, however it is
     * called and over whichever link.
     */
    internal fun to(host: StateFlow<Shown.OnHost>) = ToHost(host)

    /** What stands behind the pages of one host, of which there is one at a time. */
    internal inner class ToHost(
        private val host: StateFlow<Shown.OnHost>,
    ) {
        private val room = Room(memory)

        /** What one load of a page has in its frames. */
        fun views() = Views(host, room)

        /**
         * What stands behind a page that is about to be loaded from [page]. Close the one before first.
         *
         * [files] has what the phone keeps for the host's pages. [between] is what the app and the page
         * have to say to each other for the user. [post] gives the page a text. All of them are called on
         * a thread of the app's, never by two at once, and must neither wait nor change the order: WebView
         * takes a message on Android's main thread alone, so [post] hands each one over to that. It is not
         * called before the page has said hello.
         */
        fun page(
            page: OpenPage,
            files: HostUi,
            between: PageCalls.Between,
            post: (String) -> Unit,
        ): PageCalls {
            val (look, drafts) = files.look to files.drafts
            return page(PageCalls.ItsUi(page.ui, page.newer, look, drafts, between), post)
        }

        fun page(
            ui: PageCalls.ItsUi,
            post: (String) -> Unit,
        ): PageCalls = PageCalls(around, ui, host, room, scope, post)
    }
}
