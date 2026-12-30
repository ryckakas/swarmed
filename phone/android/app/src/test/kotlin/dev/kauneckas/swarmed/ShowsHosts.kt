package dev.kauneckas.swarmed

import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PixelMap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.MadeUpUi
import dev.kauneckas.swarmed.page.ScriptedLink
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Rule

/** What the tests share that have the whole app show one of several hosts, each with a page. */
open class ShowsHosts {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val ui = MadeUpUi("one")
    private val asks =
        ScriptedLink().apply {
            answers = { Asked.Answered(ui.answers((it.what as Request.What.File).path)) }
        }
    internal val studio = host("Studio", 7)
    internal val mac = host("Mac", 8)
    internal val attic = host("Attic", 9)
    internal val hosts get() = compose.app.hosts
    internal val web get() = compose.app.web

    internal fun host(
        name: String,
        id: Byte,
        colour: HostColour = HostColour.Blue,
        stands: Stands = Stands.Paired,
    ) = KnownHost(HostId(ByteArray(32) { id }), name, colour, stands)

    /** The WebView with the page of [host] that was opened last. */
    internal fun page(host: KnownHost): ScriptedView =
        web.opened.last { it.profile == host.profile }

    internal fun on(
        host: KnownHost,
        standing: Standing = ui.up,
    ) = Shown.OnHost(host, MutableStateFlow(standing), asks)

    internal fun shows(host: KnownHost) {
        compose.runOnUiThread { hosts.shows(on(host)) }
        compose.waitForIdle()
    }

    /** The page says that this [colour] is behind it, which the app reads on a thread of its own. */
    internal fun draws(
        host: KnownHost,
        colour: String,
    ) {
        compose.runOnUiThread { page(host).draws() }
        page(host).says("""{"type":"look","text":"$colour","background":"$colour"}""")
        compose.waitUntil {
            compose.app.pages.alive.value.shown
                ?.ui
                ?.look
                ?.now
                ?.value
                ?.text == colour
        }
        compose.waitForIdle()
    }

    internal fun opensList() {
        compose.runOnUiThread { compose.app.list.open() }
        compose.waitForIdle()
    }

    /** What the system's bars take is nothing here, and the [keyboard] this much, in dp. */
    internal fun takes(keyboard: Int) {
        val density = compose.activity.resources.displayMetrics.density
        val room = Insets.of(0, 0, 0, (keyboard * density).toInt())
        val insets =
            WindowInsetsCompat
                .Builder()
                .setInsets(WindowInsetsCompat.Type.ime(), room)
                .build()
        val content = compose.activity.findViewById<ViewGroup>(android.R.id.content)
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(content, insets) }
        compose.waitForIdle()
    }

    /** Where the page begins in the window, in dp. */
    internal fun top(host: KnownHost): Float =
        page(host).view.inDp { IntArray(2).also(::getLocationInWindow)[1] }

    internal fun height(host: KnownHost): Float = page(host).view.inDp { height }

    private fun View.inDp(what: View.() -> Int): Float = what() / resources.displayMetrics.density

    internal fun readOut(host: KnownHost) = page(host).view.importantForAccessibility

    internal fun drawn(): PixelMap = compose.onRoot().captureToImage().toPixelMap()

    internal fun corner(): Color = drawn()[0, 0]

    internal fun takesBack(): Boolean {
        compose.waitForIdle()
        return compose.activity.onBackPressedDispatcher.hasEnabledCallbacks()
    }

    internal companion object {
        const val NOT_READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        val PLUM = Color(0xff201828)

        /** What the row of the shown host says while nothing is amiss with its made-up page. */
        const val SHOWN = "Shown. Swarmed 0.4.41"
    }
}
