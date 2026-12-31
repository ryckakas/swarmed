package dev.kauneckas.swarmed.lock

import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.paragraphs
import dev.kauneckas.swarmed.press
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What there is to see and to press while the app is locked. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class LockScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `it says what to do, and its button asks`() {
        var pressed = 0
        compose.draw { LockScreen(says = null) { pressed++ } }
        compose.assertOn("Swarmed is locked")
        val said = compose.paragraphs()
        assertTrue("$said", "Unlock it the way you unlock this phone." in said)
        assertFalse("$said", said.any { "Android" in it })
        compose.press("Unlock")
        assertEquals(1, pressed)
    }

    @Test
    fun `it says what Android said`() {
        compose.draw { LockScreen(says = "No hardware.") {} }
        val said = compose.paragraphs()
        assertTrue("$said", "Android could not ask. It says: No hardware." in said)
    }
}
