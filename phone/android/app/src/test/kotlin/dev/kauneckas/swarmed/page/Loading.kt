package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.madeUpBridge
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
) {
    private val host =
        MutableStateFlow(
            Shown.OnHost(Bridged.host("Studio"), MutableStateFlow(UP), ScriptedLink()),
        )
    private val bridge = madeUpBridge(StandardTestDispatcher(test.testScheduler))
    val loads =
        PageLoads(ui::open) { page, post ->
            bridge.to(host).page(page, ui.look, PageCalls.Wishes(), post)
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
