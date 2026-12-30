package dev.kauneckas.swarmed.list

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.pressSpoken
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.text
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** One host of the list: what the user knows it by, and how the link to it stands. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class OneHostScreenTest : ShowsHosts() {
    private val alike = "Another host has this name and this colour already."

    @Before
    fun theListIsOpen() {
        shows(studio)
        draws(studio, "#201828")
        shows(mac)
        draws(mac, "#ffffff")
        opensList()
    }

    @Test
    fun `a new name and colour are kept by Done and by Back, and lead to the list`() {
        val leaves = listOf({ compose.press("Done") }, { compose.back() })
        for ((leave, name) in leaves zip listOf("Rack", "Shelf")) {
            looksAt("Studio")
            assertEquals(listOf("Done", "Unpair"), compose.buttons().map { it.text() })
            field().assert(hasText("Studio")).performTextReplacement(name)
            colour("Green").performScrollTo().performClick()
            leave()
            compose.assertOn("Your hosts")
            assertEquals(studio.id, hosts.described?.id)
            assertEquals(name, hosts.described?.name)
            assertEquals(HostColour.Green, hosts.described?.colour)
        }
        assertEquals(listOf("describe", "describe"), hosts.log)
    }

    @Test
    fun `with nothing changed there is nothing to keep`() {
        for (leave in listOf({ compose.press("Done") }, { compose.back() })) {
            looksAt("Studio")
            leave()
            compose.assertOn("Your hosts")
        }
        hosts.keeps = false
        looksAt("Studio")
        compose.press("Done")
        compose.assertOn("Your hosts")
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `what could not be kept is said in its place and stays, and Back leaves the second time`() {
        hosts.keeps = false
        looksAt("Studio")
        field().performTextReplacement("Rack")
        val before = place("The host's colour")
        compose.press("Done")
        compose.onNodeWithText("It was not kept. Try again.").assertIsDisplayed()
        assertEquals(before, place("The host's colour"))
        field().assert(hasText("Rack"))
        compose.back()
        compose.assertOn("Your hosts")

        looksAt("Studio")
        field().assert(hasText("Studio")).performTextReplacement("Rack")
        compose.back()
        compose.assertOn("Studio")
        hosts.keeps = true
        compose.press("Done")
        compose.assertOn("Your hosts")
        assertEquals("Rack", hosts.described?.name)
    }

    @Test
    fun `one that looks like another host is told of in a place of its own, and is not refused`() {
        looksAt("Studio")
        compose.onNodeWithText(alike).assertDoesNotExist()
        val before = compose.buttons().map { it.fetchSemanticsNode().boundsInRoot }
        field().performTextReplacement(" Mac ")
        compose.onNodeWithText(alike).assertIsDisplayed()
        assertEquals(before, compose.buttons().map { it.fetchSemanticsNode().boundsInRoot })
        colour("Violet").performClick()
        compose.onNodeWithText(alike).assertDoesNotExist()
        colour("Blue").performClick()
        compose.onNodeWithText(alike).assertIsDisplayed()
        compose.press("Done")
        compose.assertOn("Your hosts")
        assertEquals("Mac", hosts.described?.name?.trim())
    }

    @Test
    fun `the words on the link stay where they are as another host looks the same`() {
        looksAt("Mac")
        val before = place("Connected through a relay")
        field().performTextReplacement("Studio")
        compose.onNodeWithText(alike).assertIsDisplayed()
        assertEquals(before, place("Connected through a relay"))
    }

    @Test
    fun `the shown host alone says how the link to it stands, and what helps`() {
        looksAt("Mac")
        compose.onNodeWithText("Connected through a relay").assertExists()
        compose.onNodeWithText("The host runs Swarmed 0.4.41.").assertExists()
        compose.onNodeWithText("Try again").assertDoesNotExist()
        compose.back()

        val fails = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
        compose.runOnUiThread { hosts.shows(on(mac, fails)) }
        looksAt("Mac")
        compose.onNodeWithText("The host does not answer").assertExists()
        val buttons = listOf("Try again", "Done", "Unpair")
        assertEquals(buttons, compose.buttons().map { it.text() })
        hosts.triedAgain = CompletableDeferred()
        compose.press("Try again")
        compose.onNode(hasStateDescription("Trying")).assertIsDisplayed()
        assertEquals(listOf("try again"), hosts.log)
        compose.back()

        looksAt("Studio")
        compose.onNodeWithText("The host does not answer").assertDoesNotExist()
        compose.onNodeWithText("Try again").assertDoesNotExist()
    }

    @Test
    fun `what a newer app adds is said there as well`() {
        page(mac).says("""{"type":"newer","text":"A better list"}""")
        looksAt("Mac")
        compose.waitUntil {
            compose
                .onAllNodes(hasText("A better list", substring = true))
                .fetchSemanticsNodes()
                .isNotEmpty()
        }
        val says = "This host says that a newer app would add"
        compose.onNodeWithText(says, substring = true).assertExists()
    }

    @Test
    fun `a host whose key cannot be read says there what to do`() {
        hosts.shown.value = Shown.KeyUnreadable(studio)
        looksAt("Studio")
        compose.onNodeWithText("This phone cannot read its key for this host").assertExists()
        compose.onNodeWithText("Try again").assertIsDisplayed()
        compose.back()
        looksAt("Mac")
        compose.onNodeWithText("Try again").assertDoesNotExist()
    }

    @Test
    fun `Back closes one thing at a time, the question, the host, the list, and then the app`() {
        looksAt("Studio")
        compose.press("Unpair")
        compose.assertOn("Unpair this host?")
        compose.back()
        compose.assertOn("Studio")
        compose.back()
        compose.assertOn("Your hosts")
        compose.back()
        compose.onNode(isHeading()).assertDoesNotExist()
        assertEquals(Place.Seen, page(mac).place)
        assertEquals(false, takesBack())
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `what was typed outlives the question and turning the phone`() {
        looksAt("Studio")
        field().performTextReplacement("Rack")
        colour("Berry").performScrollTo().performClick()
        compose.press("Unpair")
        compose.activityRule.scenario.recreate()
        compose.press("Cancel")
        field().assert(hasText("Rack"))
        colour("Berry").assertIsSelected()
    }

    /** As when a page of the shown host closes the list, by a pairing that is done. */
    @Test
    fun `whoever comes back to the list begins at it`() {
        looksAt("Studio")
        compose.runOnUiThread {
            compose.app.pages.ownScreen
                .closes()
        }
        compose.waitForIdle()
        assertNull(compose.app.list.one.value)
        opensList()
        compose.assertOn("Your hosts")
    }

    private fun looksAt(name: String) {
        compose.pressSpoken("More about $name, Blue")
        compose.assertOn(name)
    }

    private fun field() = compose.onNode(hasSetTextAction() and hasText("The host's name"))

    private fun colour(word: String) =
        compose.onNode(
            SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.RadioButton) and
                hasContentDescription(word),
        )

    private fun place(text: String) =
        compose.onNodeWithText(text).fetchSemanticsNode().positionInRoot
}
