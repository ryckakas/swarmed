package dev.kauneckas.swarmed

import android.content.res.Configuration
import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.core.view.WindowCompat
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.MadeUpUi
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.ScriptedLink
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** The whole app with a host that has a page: which of the two is to be seen, and whose Back is. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class HostPageScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val ui = MadeUpUi("one")
    private val link = MutableStateFlow<Standing?>(null)
    private val asks =
        ScriptedLink().apply {
            answers = { Asked.Answered(ui.answers((it.what as Request.What.File).path)) }
        }
    private val web get() = compose.app.web

    /** The WebView that there is now. */
    private val page: ScriptedView get() = web.opened.last()

    @Before
    fun paired() {
        val host = ScriptedHosts.host("Studio")
        compose.app.hosts.shown.value = Shown.OnHost(host, link, asks)
        compose.waitForIdle()
    }

    @Test
    fun `the app's screen stays until the page has drawn, and then the page is all there is`() {
        compose.assertOn("Studio")
        assertEquals(0, web.opened.size)
        now(ui.up)
        compose.assertOn("Studio")
        compose.onNodeWithText("The host's screens are loading.", substring = true).assertExists()
        assertTrue("it can draw beneath", page.view.isAttachedToWindow)
        assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS, readOut())

        draws()
        assertOnPage()
        compose.onNodeWithText("Rust 1.2.3").assertDoesNotExist()
        assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO, readOut())
    }

    @Test
    fun `the page stays as the link goes and comes, and it is the same one`() {
        now(ui.up)
        draws()
        val lost = Standing.Reaching(ReachFailed.NotReached(Unreached.Phone))
        for (standing in listOf(lost, null, ui.up, Standing.Stopped, ui.up)) {
            now(standing)
            assertOnPage()
        }
        assertEquals(1, web.opened.size)
    }

    @Test
    fun `each host's page is in a WebView for that host, also after another's was shown`() {
        val studio = ScriptedHosts.host("Studio")
        val mac = KnownHost(HostId(ByteArray(32) { 8 }), "Mac", HostColour.Green, Stands.Paired)
        now(ui.up)
        for (host in listOf(mac, studio)) {
            compose.app.hosts.shown.value = Shown.OnHost(host, link, asks)
            compose.waitForIdle()
        }
        assertEquals(listOf(studio.id, mac.id, studio.id), web.opened.map { it.host })
        assertEquals(listOf(true, true, false), web.opened.map { it.isClosed })
    }

    @Test
    fun `a phone that is not paired any more has the app's screen, with the way to pair again`() {
        now(ui.up)
        draws()
        now(Standing.Over(ReachFailed.NotPaired))
        compose.assertOn("Studio")
        assertTrue(page.isClosed)
        assertEquals(listOf("Pair again"), compose.buttons().map { it.text() })
    }

    @Test
    fun `why a page does not come is said where the host is, and tried again from there`() {
        val lowest = compose.activity.resources.getInteger(R.integer.lowest_webview)
        val said =
            mapOf(
                Misfit.Old(99) to "This phone has version 99.",
                Misfit.None to "This phone has none, or it is turned off.",
                Misfit.Unreadable to "The app cannot read which version this phone has.",
                Misfit.Lacks(999) to "This phone has version 999, but without something that",
            )
        web.misfit = Misfit.Old(99)
        now(ui.up)
        compose.onNodeWithText("This phone's WebView is too old").assertExists()
        for ((misfit, has) in said) {
            web.misfit = misfit
            compose.press("Try again")
            val words = "needs version $lowest or newer. $has"
            compose.onNodeWithText(words, substring = true).assertExists()
        }
        compose.onNodeWithText("This phone cannot show the host's screens").assertExists()
        assertEquals(0, web.opened.size)
        web.misfit = null
        compose.press("Try again")
        assertEquals(1, web.opened.size)
        assertEquals("the link needs no try", emptyList<String>(), compose.app.hosts.log)
        draws()
        assertOnPage()
    }

    @Test
    fun `a page that never has its screens there is said to show nothing, and is made anew`() {
        now(ui.up)
        page.loads()
        page.says(ScriptedView.HELLO)
        page.says("""{"type":"newer","text":"Photos"}""")
        compose.assertOn("Studio")
        compose.mainClock.advanceTimeBy(PageOnScreen.LONGEST.inWholeMilliseconds + 1000)
        compose.waitForIdle()
        compose.onNodeWithText("The host's screens do not open").assertExists()
        val before = page
        compose.press("Try again")
        assertTrue(before.isClosed)
        assertEquals(2, web.opened.size)
        draws()
        assertOnPage()
    }

    @Test
    fun `while somebody pairs there is no page, and after that it comes back`() {
        web.shutsOff = false
        now(ui.up)
        compose.press("Scan or paste a code")
        compose.assertOn("Pair with a host")
        web.shutsOff = true
        compose.back()
        draws()
        assertOnPage()
    }

    @Test
    fun `Back closes what is open in the page, and leaves the app when nothing is`() {
        now(ui.up)
        assertFalse(takesBack())
        draws()
        assertFalse(takesBack())
        opens(1)
        compose.back()
        compose.waitUntil { page.told.any { (_, text) -> """"back"""" in text } }
        assertFalse("not before the page answers", takesBack())
        opens(1)
        opens(0)
    }

    @Test
    fun `Back is not the page's while the app's own screen is over it`() {
        now(ui.up)
        page.loads()
        page.says(ScriptedView.HELLO)
        page.says(layers(1))
        compose.waitUntil {
            page.loads.speaking.value
                ?.takesBack
                ?.value == true
        }
        compose.waitForIdle()
        assertFalse(takesBack())
    }

    @Test
    fun `a renderer that goes has the app's screen come back until the next page has drawn`() {
        now(ui.up)
        draws()
        val before = page
        before.gone.value = true
        compose.waitForIdle()
        compose.assertOn("Studio")
        assertNull("it is out of the window", before.view.parent)
        assertTrue(page.view.isAttachedToWindow)
        draws()
        assertOnPage()
    }

    @Test
    @Config(qualifiers = "notnight")
    fun `turning the phone, larger text and the dark keep the page, and it follows them`() {
        now(ui.up)
        draws()
        val screen = compose.activity
        assertEquals(1f, page.fontScale)
        assertEquals(LIGHT, page.background)

        changes { RuntimeEnvironment.setFontScale(1.5f) }
        assertEquals(1.5f, page.fontScale)
        changes { RuntimeEnvironment.setQualifiers("+land") }
        changes { RuntimeEnvironment.setQualifiers("+night") }
        assertEquals(DARK, page.background)
        assertSame(screen, compose.activity)
        assertOnPage()
        assertEquals(1, web.opened.size)
    }

    @Test
    @Config(qualifiers = "notnight")
    fun `a dark page on a light phone has its colour around it, only while it is seen`() {
        now(ui.up)
        page.loads()
        page.says(ScriptedView.HELLO)
        looks("#201828")
        assertAround(LIGHT, signsAreDark = true)
        draws("another way")
        assertAround(PLUM, signsAreDark = false)

        // Which has the activity think again of the signs.
        changes { RuntimeEnvironment.setFontScale(1.5f) }
        assertAround(PLUM, signsAreDark = false)
        page.gone.value = true
        compose.waitForIdle()
        assertAround(LIGHT, signsAreDark = true)
        draws()
        assertAround(PLUM, signsAreDark = false)
        now(Standing.Over(ReachFailed.NotPaired))
        compose.assertOn("Studio")
        assertAround(LIGHT, signsAreDark = true, behindPage = null)
    }

    @Test
    @Config(qualifiers = "night")
    fun `a page that turns light has light around it, and one without a colour has the app's`() {
        now(ui.up)
        draws()
        assertAround(DARK, signsAreDark = false)
        looks("#ffffff")
        assertAround(WHITE, signsAreDark = true)
        changes { RuntimeEnvironment.setQualifiers("+land") }
        assertAround(WHITE, signsAreDark = true)
        looks("white")
        assertAround(DARK, signsAreDark = false)
    }

    /** The page says that this is behind it, which the app reads on a thread of its own. */
    private fun looks(background: String) {
        page.says("""{"type":"look","text":"$background","background":"$background"}""")
        val pages = checkNotNull(compose.app.running.value).pages
        compose.waitUntil {
            pages.shown.value
                ?.ui
                ?.look
                ?.now
                ?.value
                ?.text == background
        }
        compose.waitForIdle()
    }

    /** What is at the window's corner, where the system's bars are, and what the page stands on. */
    private fun assertAround(
        colour: Int,
        signsAreDark: Boolean,
        behindPage: Int? = colour,
    ) {
        val drawn = compose.onRoot().captureToImage().toPixelMap()[0, 0]
        assertEquals(Color(colour), drawn)
        if (behindPage != null) assertEquals(behindPage, page.background)
        val window = compose.activity.window
        val signs = WindowCompat.getInsetsController(window, window.decorView)
        assertEquals(signsAreDark, signs.isAppearanceLightStatusBars)
        assertEquals(signsAreDark, signs.isAppearanceLightNavigationBars)
    }

    /** As Android tells an activity that the manifest has stay through a change. */
    private fun changes(how: () -> Unit) {
        compose.runOnUiThread {
            how()
            val next = Configuration(compose.app.resources.configuration)
            compose.activity.window.decorView
                .dispatchConfigurationChanged(next)
            compose.activity.onConfigurationChanged(next)
        }
        compose.waitForIdle()
    }

    private fun now(standing: Standing?) {
        link.value = standing
        compose.waitForIdle()
    }

    private fun draws(way: Any = page) {
        compose.runOnUiThread { page.draws(way) }
        compose.waitForIdle()
    }

    private fun opens(layers: Int) {
        page.says(layers(layers))
        compose.waitUntil { takesBack() == layers > 0 }
    }

    private fun takesBack(): Boolean {
        compose.waitForIdle()
        return compose.activity.onBackPressedDispatcher.hasEnabledCallbacks()
    }

    private fun readOut() = page.view.importantForAccessibility

    private fun assertOnPage() {
        compose.onNode(isHeading()).assertDoesNotExist()
        assertFalse(page.isClosed)
        assertNotNull(page.view.parent as? ViewGroup)
    }

    private companion object {
        const val LIGHT = 0xfff1e8ee.toInt()
        const val DARK = 0xff1a1420.toInt()
        const val PLUM = 0xff201828.toInt()
        const val WHITE = 0xffffffff.toInt()
    }
}
