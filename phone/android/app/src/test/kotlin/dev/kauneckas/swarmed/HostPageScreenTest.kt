package dev.kauneckas.swarmed

import android.content.res.Configuration
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.core.view.WindowCompat
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.LIST_FILE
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
import org.json.JSONObject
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
        compose.app.hosts.shows(Shown.OnHost(host, link, asks))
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
        assertEquals(NOT_READ_OUT, readOut())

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
    fun `the page is told how this phone writes its times, as it is set at that moment`() {
        now(ui.up)
        for ((before, hours) in listOf("12", "24").withIndex()) {
            val settings = compose.activity.contentResolver
            Settings.System.putString(settings, Settings.System.TIME_12_24, hours)
            draws(hours)
            // The app reads what a page says beside the screen, which may take a while.
            compose.waitUntil { hellos().size > before }
        }
        val clocks = hellos().map { (way, hello) -> way to hello["clock"] }
        assertEquals(listOf("12" to 12, "24" to 24), clocks)
    }

    @Test
    fun `a phone that is not paired any more has the app's screen, with the way to pair again`() {
        now(ui.up)
        draws()
        now(Standing.Over(ReachFailed.NotPaired))
        compose.assertOn("Studio")
        assertTrue(page.isClosed)
        assertEquals(listOf("Pair again", "Your hosts"), compose.buttons().map { it.text() })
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
    fun `a page that the host names and does not hand out is tried again from there`() {
        val none = Asked.Answered(MadeUpUi.refusal(404))
        val has = asks.answers
        asks.answers = {
            val isList = (it.what as Request.What.File).path == "/$LIST_FILE"
            if (isList) none else has(it)
        }
        now(ui.up)
        val said = "The Swarmed there has no screens for this app."
        compose.onNodeWithText(said, substring = true).assertExists()
        asks.answers = has
        compose.press("Try again")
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
    fun `while somebody pairs the page is not seen, and after that it is there as it was`() {
        now(ui.up)
        compose.runOnUiThread { compose.app.pairer.start() }
        draws()
        compose.assertOn("Pair with a host")
        assertEquals(NOT_READ_OUT, readOut())
        compose.back()
        assertOnPage()
        assertEquals(1, web.opened.size)
    }

    @Test
    fun `the page leads to the list of hosts, from which the host and Back lead to it again`() {
        now(ui.up)
        draws()
        for (goesBack in listOf({ compose.pressSpoken("Studio, Blue") }, compose::back)) {
            asksForTheAppsOwn()
            compose.assertOn("Your hosts")
            assertEquals(NOT_READ_OUT, readOut())
            assertFalse("nobody types into it unseen", page.view.isFocusable)

            // Neither a link that goes nor one that comes takes the user away from there.
            val lost = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
            now(lost)
            compose.assertOn("Your hosts")
            now(ui.up)
            compose.assertOn("Your hosts")
            goesBack()
            assertOnPage()
            assertTrue(page.view.isFocusableInTouchMode)
        }
        assertEquals("with what was typed there", 1, web.opened.size)
        assertFalse("Back leaves the app again", takesBack())
    }

    /** Whoever goes on from there to pair, and thinks better of it, has two steps back. */
    @Test
    fun `from the way to pair Back leads to the list of hosts, and then to the page`() {
        now(ui.up)
        draws()
        asksForTheAppsOwn()
        compose.press("Pair with another host")
        compose.assertOn("Pair with a host")
        compose.back()
        compose.assertOn("Your hosts")
        compose.back()
        assertOnPage()
        assertEquals(1, web.opened.size)
    }

    @Test
    fun `the shown host's own screen says how its link stands, and helps with that`() {
        now(ui.up)
        draws()
        asksForTheAppsOwn()
        compose.pressSpoken("More about Studio, Blue")
        compose.assertOn("Studio")
        val offered = listOf("Done", "Unpair")
        assertEquals(offered, compose.buttons().map { it.text() })
        compose.onNodeWithText("Connected through a relay").assertExists()
        now(Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer)))
        compose.onNodeWithText("The host does not answer").assertExists()
        assertEquals(listOf("Try again") + offered, compose.buttons().map { it.text() })
        compose.press("Try again")
        assertEquals(listOf("try again"), compose.app.hosts.log)
        now(Standing.Over(ReachFailed.NotPaired))
        compose.onNodeWithText("This phone is not paired any more").assertExists()
        assertEquals(offered, compose.buttons().map { it.text() })
    }

    @Test
    fun `what the page says that a newer app would add ends its host's own screen, as text`() {
        now(ui.up)
        draws()
        page.says(
            """{"type":"newer","text":"Photos in a message\nhttps://get.example\nAgents' views"}""",
        )
        asksForTheAppsOwn()
        compose.pressSpoken("More about Studio, Blue")
        val adds = compose.onNodeWithText(NEWER, substring = true)
        adds.assertExists()
        val words = adds.fetchSemanticsNode().config[SemanticsProperties.Text].map { it.text }
        val lines = listOf(NEWER, "Photos in a message", "Agents' views")
        assertEquals(lines, words)
        adds.assertHasNoClickAction()
        val state = compose.onNodeWithText("Connected through a relay")
        val top = state.fetchSemanticsNode().positionInRoot.y
        assertTrue(adds.fetchSemanticsNode().positionInRoot.y > top)
    }

    /** All of it is on the phone, and only the link is not up: a link would not mend this. */
    @Test
    fun `a page that cannot be seen is said to be so also without a link`() {
        now(ui.up)
        draws()
        now(Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer)))
        repeat(3) {
            compose.runOnUiThread { page.gone.value = true }
            compose.waitForIdle()
        }
        compose.assertOn("Studio")
        compose.onNodeWithText("The host's screens closed again and again").assertExists()
        compose.press("Try again")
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

    @Test
    @Config(qualifiers = "notnight")
    fun `the app's own screen has its colours on a light phone, whatever the dark page has`() =
        takeTurns("#201828", pages = PLUM, apps = LIGHT)

    @Test
    @Config(qualifiers = "night")
    fun `the app's own screen has its colours on a dark phone, whatever the light page has`() =
        takeTurns("#ffffff", pages = WHITE, apps = DARK)

    /** The page and each screen of the app's own that comes over it, there and back. */
    private fun takeTurns(
        background: String,
        pages: Int,
        apps: Int,
    ) {
        val onPage = {
            assertOnPage()
            assertAround(pages, signsAreDark = pages == WHITE)
        }
        val onTheAppsOwn = { heading: String ->
            compose.assertOn(heading)
            assertAround(apps, signsAreDark = apps == LIGHT)
        }
        now(ui.up)
        onTheAppsOwn("Studio")
        draws()
        looks(background)
        onPage()
        asksForTheAppsOwn()
        onTheAppsOwn("Your hosts")
        // Which has the activity think again of the signs.
        changes { RuntimeEnvironment.setFontScale(1.5f) }
        onTheAppsOwn("Your hosts")
        compose.press("Pair with another host")
        onTheAppsOwn("Pair with a host")
        compose.back()
        onTheAppsOwn("Your hosts")
        compose.back()
        onPage()
        assertEquals(1, web.opened.size)
    }

    /** The page says that this is behind it, which the app reads on a thread of its own. */
    private fun looks(background: String) {
        page.says("""{"type":"look","text":"$background","background":"$background"}""")
        val pages = checkNotNull(compose.app.running.value).pages
        compose.waitUntil {
            pages.alive.value.shown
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

    /** The app's answers to each hello, by the way back that each went. More may come meanwhile. */
    private fun hellos() =
        page.told
            .toList()
            .map { (way, text) -> way to JSONObject(text) }
            .filter { (_, said) -> said["type"] == "hello" }

    private fun opens(layers: Int) {
        page.says(layers(layers))
        compose.waitUntil { takesBack() == layers > 0 }
    }

    private fun takesBack(): Boolean {
        compose.waitForIdle()
        return compose.activity.onBackPressedDispatcher.hasEnabledCallbacks()
    }

    private fun asksForTheAppsOwn() {
        page.says("""{"type":"own-screen"}""")
        compose.waitUntil {
            compose.waitForIdle()
            readOut() == NOT_READ_OUT
        }
    }

    private fun readOut() = page.view.importantForAccessibility

    private fun assertOnPage() {
        compose.onNode(isHeading()).assertDoesNotExist()
        assertFalse(page.isClosed)
        assertNotNull(page.view.parent as? ViewGroup)
    }

    private companion object {
        const val NOT_READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        const val NEWER = "This host says that a newer app would add"
        const val LIGHT = 0xfff1e8ee.toInt()
        const val DARK = 0xff1a1420.toInt()
        const val PLUM = 0xff201828.toInt()
        const val WHITE = 0xffffffff.toInt()
    }
}
