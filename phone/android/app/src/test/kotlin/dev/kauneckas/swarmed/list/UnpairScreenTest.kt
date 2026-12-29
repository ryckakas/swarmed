package dev.kauneckas.swarmed.list

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.pressSpoken
import dev.kauneckas.swarmed.text
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** Unpairing a host, from the question to the last word on it. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class UnpairScreenTest : ShowsHosts() {
    private val asked = "is asked to take this phone off its list."
    private val mayList =
        "may still list this phone. Revoke it there: in Settings → Remote access, " +
            "or with “swarmed device revoke” in a terminal."

    @Test
    fun `it says what is lost and what is not, and Cancel changes nothing`() {
        bothAreThere()
        asks(studio)
        compose
            .onNodeWithText(
                "This phone forgets “Studio” and its screens, with everything that you typed " +
                    "there and did not send. What was begun on the host goes on.",
            ).assertIsDisplayed()
        assertEquals(listOf("Unpair", "Cancel"), compose.buttons().map { it.text() })
        compose.press("Cancel")
        compose.assertOn("Studio")
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `a host without a name is not quoted by one`() {
        shows(host("", 7))
        opensList()
        compose.pressSpoken("More about A host without a name, Blue")
        compose.press("Unpair")
        compose.onNodeWithText("This phone forgets the host and", substring = true).assertExists()
    }

    /** At every size: the finger that is still there from the press before must not do it. */
    @Test
    fun `the button that does it does not come up where the finger has just pressed`() {
        val sizes = listOf("w411dp-h891dp-port", "w891dp-h411dp-land", "w568dp-h320dp-land")
        for (size in sizes + "w320dp-h496dp-port") {
            for (scale in listOf(1f, 2f)) {
                RuntimeEnvironment.setQualifiers("+$size")
                RuntimeEnvironment.setFontScale(scale)
                compose.activityRule.scenario.recreate()
                bothAreThere()
                looksAt(studio)
                val pressed = compose.onNodeWithText("Unpair").performScrollTo().bounds()
                compose.press("Unpair")
                val does = compose.onNodeWithText("Unpair").bounds()
                assertFalse("$size, $scale: $does", does.overlaps(pressed))
                compose.press("Cancel")
                compose.back()
                compose.back()
            }
        }
    }

    @Test
    fun `while it goes on it says so, and nothing else can be done`() {
        bothAreThere()
        val done = CompletableDeferred<Unit>()
        hosts.unpairing = { done.await().also { _ -> goes(studio) } }
        asks(studio)
        val before = compose.buttons().map { it.bounds() }
        compose.press("Unpair")
        compose.onNode(hasStateDescription("Unpairing")).assertIsDisplayed()
        compose.onNodeWithText("has no room", substring = true).assertDoesNotExist()
        compose.press("Unpair")
        compose.press("Cancel")
        compose.back()
        compose.assertOn("Unpair this host?")
        assertEquals(before, compose.buttons().map { it.bounds() })
        assertEquals(listOf("unpair"), hosts.log)
        done.complete(Unit)
        compose.waitForIdle()
        compose.assertOn("Your hosts")
        row("Studio").assertDoesNotExist()
    }

    @Test
    fun `the host has a place in the list as it is asked, and until the user has read it`() {
        bothAreThere()
        val name = "Studio"
        hosts.unpairing = { goes(studio, isAsked = true) }
        asks(studio)
        compose.press("Unpair")
        compose.assertOn("Your hosts")
        val row = compose.onNodeWithText("$name $asked").assertIsDisplayed().bounds()
        compose.onNodeWithText("OK").assertDoesNotExist()
        val others = row("Mac").bounds()
        assertTrue("no host moves as it leaves", others.bottom <= row.top)

        tells(RemovedHost(studio.id, name, studio.colour, isAsked = false))
        compose.onNodeWithText("$name $mayList").assertIsDisplayed()
        assertEquals(others, row("Mac").bounds())
        compose.press("OK")
        compose.onNodeWithText(name, substring = true).assertDoesNotExist()
        assertEquals(listOf("unpair", "is read"), hosts.log)
        compose.back()
        assertEquals(Place.Seen, page(mac).place)
    }

    @Test
    fun `one that took the phone off its list goes from the list by itself`() {
        bothAreThere()
        hosts.unpairing = { goes(studio, isAsked = true) }
        asks(studio)
        compose.press("Unpair")
        tells()
        compose.assertOn("Your hosts")
        compose.onNodeWithText("Studio", substring = true).assertDoesNotExist()
        assertEquals(listOf("unpair"), hosts.log)
    }

    @Test
    fun `without room on the phone it says that nothing was changed, and can be done again`() {
        bothAreThere()
        hosts.keeps = false
        asks(studio)
        val before = compose.buttons().map { it.bounds() }
        compose.press("Unpair")
        val said =
            "This phone has no room to save that, " +
                "Nothing was changed. Make room on the phone, then unpair again."
        assertEquals(said, compose.onNodeWithText("Nothing was changed", substring = true).text())
        compose.onNodeWithText("This phone forgets", substring = true).assertDoesNotExist()
        assertEquals(before, compose.buttons().map { it.bounds() })
        compose.back()
        compose.assertOn("Studio")

        compose.press("Unpair")
        compose.onNodeWithText("This phone forgets", substring = true).assertExists()
        compose.press("Unpair")
        hosts.keeps = true
        hosts.unpairing = { goes(studio) }
        compose.press("Unpair")
        compose.assertOn("Your hosts")
        assertEquals(List(3) { "unpair" }, hosts.log)
    }

    /** They did not choose the other one, so its page is not what they see next. */
    @Test
    fun `after the host that was shown the user is in the list, and another one is shown`() {
        bothAreThere()
        hosts.unpairing = {
            goes(mac)
            hosts.shown.value = on(studio)
        }
        asks(mac)
        compose.press("Unpair")
        compose.assertOn("Your hosts")
        compose.onNode(hasStateDescription("Shown")).assertExists()
        assertEquals(Place.Behind, page(studio).place)
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
    }

    @Test
    fun `after the last one the start says it, until the user has read it`() {
        shows(studio)
        draws(studio, "#ffffff")
        opensList()
        hosts.unpairing = {
            goes(studio, isAsked = true)
            hosts.shown.value = Shown.Nobody
        }
        asks(studio)
        compose.press("Unpair")
        compose.assertOn("Pair with a host")
        compose.onNodeWithText("Studio $asked").assertIsDisplayed()
        assertFalse("Back leaves the app", takesBack())
        tells(RemovedHost(studio.id, "Studio", studio.colour, isAsked = false))
        compose.activityRule.scenario.recreate()
        compose.onNodeWithText("Studio $mayList").assertIsDisplayed()
        compose.press("OK")
        compose.onNodeWithText("Studio", substring = true).assertDoesNotExist()
        compose.assertOn("Pair with a host")
        assertEquals(listOf("unpair", "is read"), hosts.log)
    }

    /** With a host left the list has it, and the start is only where another is paired. */
    @Test
    fun `with a host left the start says nothing of it`() {
        bothAreThere()
        tells(RemovedHost(HostId(ByteArray(32) { 3 }), "Rack", studio.colour, isAsked = false))
        opensList()
        compose.onNodeWithText("Rack $mayList").assertIsDisplayed()
        compose.press("Pair with another host")
        compose.assertOn("Pair with a host")
        compose.onNodeWithText("Rack", substring = true).assertDoesNotExist()
    }

    @Test
    fun `a removed host without a name, or with one the other way round, is told of too`() {
        bothAreThere()
        val names = listOf("", "\u05de\u05d7\u05e9\u05d1!")
        val gone =
            names.mapIndexed { index, name ->
                RemovedHost(
                    HostId(ByteArray(32) { (index + 1).toByte() }),
                    name,
                    studio.colour,
                    false,
                )
            }
        tells(*gone.toTypedArray())
        opensList()
        compose.onNodeWithText("A host without a name $mayList").assertIsDisplayed()
        val shown = compose.onNodeWithText(names.last(), substring = true)
        val said = shown.assertIsDisplayed().text()
        // Its own sign stays with it, and is not drawn among the words that follow.
        assertTrue(said, said.indexOf(names.last()) > 0 && said.endsWith(mayList))
    }

    private fun bothAreThere() {
        shows(studio)
        draws(studio, "#201828")
        shows(mac)
        draws(mac, "#ffffff")
    }

    private fun looksAt(host: KnownHost) {
        opensList()
        val spoken = "More about ${host.name}, Blue"
        compose.onNodeWithContentDescription(spoken).performScrollTo()
        compose.pressSpoken(spoken)
    }

    private fun asks(host: KnownHost) {
        looksAt(host)
        compose.press("Unpair")
        compose.assertOn("Unpair this host?")
    }

    /** The phone has forgotten it, as [Hosts.unpair][dev.kauneckas.swarmed.hosts.Hosts.unpair] does. */
    private fun goes(
        host: KnownHost,
        isAsked: Boolean = false,
    ) {
        hosts.all.value = hosts.all.value.filter { it.id != host.id }
        if (isAsked) hosts.gone.value = listOf(RemovedHost(host.id, host.name, host.colour, true))
    }

    private fun tells(vararg gone: RemovedHost) {
        hosts.gone.value = gone.toList()
        compose.waitForIdle()
    }

    private fun row(name: String) = compose.onNodeWithContentDescription("$name, Blue")

    private fun SemanticsNodeInteraction.bounds(): Rect = fetchSemanticsNode().boundsInRoot
}
