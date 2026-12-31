package dev.kauneckas.swarmed.page

import android.content.Context
import android.view.View
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * Android's WebView as a test has it: it loads nothing by itself and draws when the test says so. There
 * is one for each start of the app.
 */
class ScriptedWeb(
    /** Each profile that there is on the phone, by its name, with what pages have kept in it. */
    val profiles: MutableMap<String, String> = mutableMapOf(),
) : Web {
    var misfit: Misfit? = null
    var shutsOff = true

    /** Every WebView there was, in order. */
    val opened = mutableListOf<ScriptedView>()

    /** Whether it was needed for the profiles of forgotten hosts, for which alone it takes a while. */
    var isAskedToDelete = false
        private set

    /** Whether it was needed or asked for anything, by which Android loads it. */
    var isLoaded = false
        private set

    /** The profiles that were used since the start. */
    private val used = mutableSetOf<String>()

    override fun misfit(): Misfit? = misfit.also { isLoaded = true }

    override suspend fun shutOff(): Boolean = shutsOff.also { isLoaded = true }

    override fun open(
        screen: Context,
        profile: String,
        loads: PageLoads,
    ): HostView {
        isLoaded = true
        profiles.putIfAbsent(profile, "")
        used += profile
        return ScriptedView(screen, profile, loads).also { opened += it }
    }

    override fun empty(profile: String) {
        isLoaded = true
        check(
            opened.none { it.profile == profile && !it.isClosed },
        ) { "a page keeps something again" }
        // To empty one is to use it.
        profiles.computeIfPresent(profile) { _, _ -> "".also { used += profile } }
    }

    /** As Android's own, it deletes none that was used since the start. */
    override fun delete(profiles: Set<String>): Set<String> {
        isLoaded = true
        isAskedToDelete = true
        this.profiles -= profiles - used
        return profiles - this.profiles.keys
    }
}

class ScriptedView(
    screen: Context,
    val profile: String,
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
    var place = Place.Behind
        private set

    /** Whether WebView may still have what drew the page, also once this is closed. */
    var hasRenderer = true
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

    override fun isAt(place: Place) {
        this.place = place
    }

    override fun endsRenderer() {
        check(!isClosed) { "WebView names no renderer of one that is destroyed" }
        hasRenderer = false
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
