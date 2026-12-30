package dev.kauneckas.swarmed.pairing

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.paste
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.text
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** The question whether to make a new key, from the ending that leads to it to what comes of a yes. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port")
class NewKeyScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val hosts get() = compose.app.hosts

    @Before
    fun theKeyIsNotFound() {
        hosts.notReady = Ready.KeyNotFound
    }

    @Test
    fun `it says what is lost and what to do first, and Cancel and Back change nothing`() {
        compose.paste(A_CODE)
        for (leave in listOf({ compose.press("Cancel") }, { compose.back() })) {
            compose.press(MAKE)
            compose.assertOn(QUESTION)
            for (words in listOf(
                "It takes the place of the key that this phone cannot read now. Every other host " +
                    "that this phone is paired with then has to be paired again, with a new code " +
                    "from each.",
                "If you have not restarted the phone yet, do that first: it may find the old key " +
                    "again.",
            )) {
                compose.onNodeWithText(words).assertIsDisplayed()
            }
            assertEquals(listOf(MAKE, "Cancel"), compose.buttons().map { it.text() })
            leave()
            compose.assertOn(ENDING)
        }
        assertEquals("nobody made one", listOf("ready"), hosts.log)
    }

    @Test
    fun `a yes goes on with the same code, and Stop leads back to the ending`() {
        compose.paste(A_CODE)
        compose.press(MAKE)
        hosts.notReady = null
        compose.press(MAKE)
        compose.assertOn("Calling the host")
        compose.press("Stop")
        compose.assertOn(ENDING)
        compose.press("Try the same code")
        compose.assertOn("Calling the host")
        assertEquals(
            listOf("ready", "ready, the others may be lost", "ready"),
            hosts.log.filter { it.startsWith("ready") },
        )
    }

    @Test
    fun `the question is still open once the phone was turned`() {
        compose.paste(A_CODE)
        compose.press(MAKE)
        RuntimeEnvironment.setQualifiers("+land")
        compose.activityRule.scenario.recreate()
        compose.assertOn(QUESTION)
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
                compose.paste(A_CODE)
                val pressed = boundsOfMake()
                compose.press(MAKE)
                val does = boundsOfMake()
                assertFalse("$size, $scale: $does", does.overlaps(pressed))
                compose.press("Cancel")
                compose.back()
            }
        }
    }

    private fun boundsOfMake(): Rect =
        compose
            .onNodeWithText(MAKE)
            .performScrollTo()
            .fetchSemanticsNode()
            .boundsInRoot

    private companion object {
        const val ENDING = "This phone cannot read its key for now"
        const val QUESTION = "Make a new key?"
        const val MAKE = "Make a new key"
    }
}
