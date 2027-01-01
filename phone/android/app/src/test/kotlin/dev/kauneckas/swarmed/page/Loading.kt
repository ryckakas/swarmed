package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.madeUpShares
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.json.JSONObject

/** What a page and the app have to say to each other where the user asks nothing of either. */
internal fun nothingBetween(bridge: Bridge) =
    PageCalls.Between(
        PageCalls.Wishes(),
        PageNotices(),
        PageShare(bridge.shares, MutableStateFlow(true), MutableStateFlow(false)) {},
    )

/** One WebView over [ui], whose pages say what a test has them say. */
@OptIn(ExperimentalCoroutinesApi::class)
class Loading internal constructor(
    private val test: TestScope,
    ui: HostUi,
    link: ScriptedLink = ScriptedLink(),
    /** What a frame shows is waited for on the very thread of the test. */
    copies: CoroutineDispatcher = Dispatchers.Default,
    shares: Shares? = null,
) {
    private val host =
        MutableStateFlow(Shown.OnHost(Bridged.host("Studio"), MutableStateFlow(UP), link))
    private val bridge =
        StandardTestDispatcher(test.testScheduler).let {
            val means = Bridge.Means(it, LARGE_HEAP, copies)
            madeUpBridge(it, means = means, shares = shares ?: madeUpShares(it))
        }
    private val way = bridge.to(host)
    private val between = nothingBetween(bridge)
    val loads =
        PageLoads(ui::open, way::views) { page, post -> way.page(page, ui, between, post) }

    /** All that was said back, each with the way that it went. */
    val log = mutableListOf<Pair<Any, JSONObject>>()

    /** The root page's text, for a new load. */
    fun root(): String? = loads.root()?.text()

    fun says(
        text: String,
        way: Any,
    ): Int? = loads.hears(text, way) { log += way to JSONObject(it) }.also { test.runCurrent() }

    fun told(
        way: Any,
        type: String,
    ): List<JSONObject> =
        log.mapNotNull { (went, said) -> said.takeIf { went == way && it["type"] == type } }
}
