package dev.kauneckas.swarmed.lock

import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.lock.SwitchStands.Says
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the lock's row says for each way in which its switch can stand, on each Android. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class SwitchWordsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val on =
        "Swarmed asks for your fingerprint, face or PIN before it opens, and again after more " +
            "than five minutes out of sight. Unlocking the phone counts for five minutes."

    private val words =
        mapOf(
            Says.On to on,
            Says.Off to "Off. Anyone who holds this phone unlocked can use your hosts.",
            Says.NoScreenLock to
                "This phone has no screen lock, so anyone who holds it can use your hosts. Set " +
                "one in the phone's settings, and Swarmed asks for it.",
            Says.NotKept to "It was not kept. Check that the phone has free storage.",
            Says.CannotAsk to
                "Android could not ask, so the lock stays on. Press it to try again.",
        )

    @Test
    fun `each has its words, and on Android 10 to 12 the lock says what it costs`() {
        for (android in 29..36) {
            val costs = " While it is on, this phone takes no screenshots of Swarmed."
            val expected = if (android < 33) words + (Says.On to on + costs) else words
            var said = emptyMap<Says, String>()
            var all = emptyList<String>()
            compose.draw {
                said = Says.entries.associateWith { it.said(android) }
                all = allThatTheRowSays(android)
            }
            assertEquals("Android $android", expected, said)
            assertEquals("Android $android", expected.values.toSet(), all.toSet())
        }
    }
}
