package dev.kauneckas.swarmed

import android.view.View
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.MadeUpUi
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.page.ScriptedLink
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The whole app with the pages of two hosts: only the one that is shown has anything of the user's. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "notnight")
class SwitchingScreensTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val ui = MadeUpUi("one")
    private val asks =
        ScriptedLink().apply {
            answers = { Asked.Answered(ui.answers((it.what as Request.What.File).path)) }
        }
    private val studio = host("Studio", 7)
    private val mac = host("Mac", 8)
    private val attic = host("Attic", 9)
    private val web get() = compose.app.web

    @Before
    fun bothWereShown() {
        shows(studio)
        draws(studio, colour = "#201828")
        shows(mac)
        draws(mac, colour = "#ffffff")
    }

    @Test
    fun `each host's page has a WebView of its own, and keeps it there and back`() {
        for (host in listOf(studio, mac, studio)) {
            shows(host)
            compose.onNode(isHeading()).assertDoesNotExist()
        }
        assertEquals(listOf(studio, mac).map { it.profile }, web.opened.map { it.profile })
        assertTrue(web.opened.all { it.view.isAttachedToWindow && !it.isClosed })
        shows(attic)
        assertEquals(listOf(false, true, false), web.opened.map { it.isClosed })
    }

    @Test
    fun `only the page that is seen has the focus, TalkBack and its place`() {
        for ((shown, waits) in listOf(mac to studio, studio to mac)) {
            shows(shown)
            assertEquals(Place.Seen, page(shown).place)
            assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO, readOut(shown))
            assertTrue(page(shown).view.isFocusable)
            assertEquals(Place.Waits, page(waits).place)
            assertEquals(NOT_READ_OUT, readOut(waits))
            assertFalse(page(waits).view.isFocusable)
        }
    }

    @Test
    fun `Back closes what is open in the page that is seen alone`() {
        page(mac).says(layers(1))
        compose.waitUntil { takesBack() }
        shows(studio)
        assertFalse("it leaves the app", takesBack())
        shows(mac)
        assertTrue(takesBack())
        page(mac).told.clear()
        page(studio).told.clear()
        compose.back()
        compose.waitUntil { page(mac).told.any { (_, text) -> """"back"""" in text } }
        assertTrue(page(studio).told.none { (_, text) -> """"back"""" in text })
    }

    @Test
    fun `the colour around the page is that of the host that is shown`() {
        assertEquals(Color.White, corner())
        shows(studio)
        assertEquals(PLUM, corner())
        shows(mac)
        assertEquals(Color.White, corner())
    }

    @Test
    fun `behind the app's own screen the page is the shown host's still`() {
        val pages = checkNotNull(compose.app.running.value).pages
        pages.ownScreen.opens()
        compose.waitForIdle()
        compose.assertOn("Mac")
        assertEquals(Place.Behind, page(mac).place)
        assertEquals(Place.Waits, page(studio).place)
        shows(studio)
        compose.assertOn("Studio")
        assertEquals(Place.Behind, page(studio).place)
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
        compose.onNode(isHeading()).assertDoesNotExist()
    }

    @Test
    fun `the renderer of the page that waits takes that page alone with it`() {
        compose.runOnUiThread { page(studio).gone.value = true }
        compose.waitForIdle()
        assertTrue(page(studio).isClosed)
        assertEquals(Place.Seen, page(mac).place)
        assertEquals(2, web.opened.size)
        shows(studio)
        compose.assertOn("Studio")
        draws(studio, colour = "#201828")
        assertEquals(Place.Seen, page(studio).place)
    }

    private fun host(
        name: String,
        id: Byte,
    ) = KnownHost(HostId(ByteArray(32) { id }), name, HostColour.Blue, Stands.Paired)

    /** The WebView with the page of [host] that was opened last. */
    private fun page(host: KnownHost): ScriptedView = web.opened.last { it.profile == host.profile }

    private fun shows(host: KnownHost) {
        compose.runOnUiThread {
            compose.app.hosts.shows(Shown.OnHost(host, MutableStateFlow(ui.up), asks))
        }
        compose.waitForIdle()
    }

    /** The page says that this [colour] is behind it, which the app reads on a thread of its own. */
    private fun draws(
        host: KnownHost,
        colour: String,
    ) {
        compose.runOnUiThread { page(host).draws() }
        page(host).says("""{"type":"look","text":"$colour","background":"$colour"}""")
        val pages = checkNotNull(compose.app.running.value).pages
        compose.waitUntil {
            pages.alive.value.shown
                ?.ui
                ?.look
                ?.now
                ?.value
                ?.text == colour
        }
        compose.waitForIdle()
    }

    private fun readOut(host: KnownHost) = page(host).view.importantForAccessibility

    private fun corner(): Color = compose.onRoot().captureToImage().toPixelMap()[0, 0]

    private fun takesBack(): Boolean {
        compose.waitForIdle()
        return compose.activity.onBackPressedDispatcher.hasEnabledCallbacks()
    }

    private companion object {
        const val NOT_READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        val PLUM = Color(0xff201828)
    }
}
