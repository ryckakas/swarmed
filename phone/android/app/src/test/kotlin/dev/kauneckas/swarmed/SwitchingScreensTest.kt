package dev.kauneckas.swarmed

import android.view.View
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.isHeading
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The whole app with the pages of two hosts: only the one that is shown has anything of the user's. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "notnight")
class SwitchingScreensTest : ShowsHosts() {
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
        compose.app.pages.ownScreen
            .opens()
        compose.waitForIdle()
        compose.assertOn("Your hosts")
        assertEquals(Place.Behind, page(mac).place)
        assertEquals(Place.Waits, page(studio).place)
        shows(studio)
        compose.assertOn("Your hosts")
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
}
