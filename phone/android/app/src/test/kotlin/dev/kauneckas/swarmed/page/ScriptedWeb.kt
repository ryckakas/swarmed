package dev.kauneckas.swarmed.page

import android.content.Context
import android.view.View
import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.flow.MutableStateFlow

/** Android's WebView as a test has it: it loads nothing by itself and draws when the test says so. */
class ScriptedWeb : Web {
    var misfit: Misfit? = null
    var shutsOff = true

    /** Every WebView there was, in order. */
    val opened = mutableListOf<ScriptedView>()

    override fun misfit(): Misfit? = misfit

    override suspend fun shutOff(): Boolean = shutsOff

    override fun open(
        screen: Context,
        host: HostId,
        loads: PageLoads,
    ): HostView = ScriptedView(screen, host, loads).also { opened += it }
}

class ScriptedView(
    screen: Context,
    val host: HostId,
    val loads: PageLoads,
) : HostView {
    override val view = View(screen)
    override val drew = MutableStateFlow(0)
    override val gone = MutableStateFlow(false)
    var fontScale = 0f
        private set
    var background = 0
        private set
    var isClosed = false
        private set

    /** All that the page was told, by what it is the way back of. */
    val told = mutableListOf<Pair<Any, String>>()

    override fun looks(
        fontScale: Float,
        background: Int,
    ) {
        this.fontScale = fontScale
        this.background = background
    }

    override fun close() {
        isClosed = true
    }

    /** WebView asks for the root page, with which a load begins. */
    fun loads(): PageFile? = loads.root()

    /** The page says [text], and [way] tells it from the ones before and after it. */
    fun says(
        text: String,
        way: Any = this,
    ): Int? = loads.hears(text, way) { told += way to it }

    /** The page is loaded, lives by the app's hello, and is on the screen. */
    fun draws(way: Any = this) {
        loads()
        says(HELLO, way)
        drew.value = checkNotNull(says(layers(0), way)) { "the page does not live yet" }
    }

    companion object {
        const val HELLO = """{"type":"hello","speaks":[1]}"""

        fun layers(open: Int) = """{"type":"layers","open":$open}"""
    }
}
