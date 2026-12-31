package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.madeUpBridge
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.json.JSONObject

/** One WebView over [ui], whose pages say what a test has them say. */
@OptIn(ExperimentalCoroutinesApi::class)
class Loading(
    private val test: TestScope,
    ui: HostUi,
    link: ScriptedLink = ScriptedLink(),
    /** What a frame shows is waited for on the very thread of the test. */
    copies: CoroutineDispatcher = Dispatchers.Default,
) {
    private val host =
        MutableStateFlow(Shown.OnHost(Bridged.host("Studio"), MutableStateFlow(UP), link))
    private val way =
        madeUpBridge(
            StandardTestDispatcher(test.testScheduler),
            copies = copies,
        ).to(host)
    val loads =
        PageLoads(ui::open, way::views) { page, post ->
            way.page(page, ui, PageCalls.Wishes(), PageNotices(), post)
        }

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
