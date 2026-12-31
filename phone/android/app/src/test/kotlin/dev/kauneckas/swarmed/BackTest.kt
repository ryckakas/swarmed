package dev.kauneckas.swarmed

import android.os.Looper
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Back with nothing open. The tests run on an Android that needs nothing for it, so they name one. */
@RunWith(RobolectricTestRunner::class)
@Config(application = android.app.Application::class)
class BackTest {
    /**
     * Draws what is composed here by a clock of its own. Compose's stands still for the rest of the
     * process once any test before this one has ended with a change that was not drawn yet.
     */
    @get:Rule
    val compose = createEmptyComposeRule()

    private val screen = Robolectric.buildActivity(ComponentActivity::class.java)
    private val activity = screen.get()

    @Test
    fun `the app goes behind before Android 12 alone, and only as the root of its task`() {
        for (android in 29..36) {
            assertEquals("$android", android < 31, goesBehind(android, isRoot = true))
            assertFalse("$android", goesBehind(android, isRoot = false))
        }
    }

    @Test
    fun `as the root of its task it does not end`() {
        opens(android = 30, isRoot = true)
        back()
        assertFalse(activity.isFinishing)
    }

    @Test
    fun `over another app's screen it ends, which leads back there`() {
        opens(android = 30, isRoot = false)
        back()
        assertTrue(activity.isFinishing)
    }

    @Test
    fun `from Android 12 on Back stays the system's`() {
        for (android in 31..36) activity.staysOnBack(android)
        assertFalse(activity.onBackPressedDispatcher.hasEnabledCallbacks())
    }

    @Test
    fun `what is open closes first, also after the app was away`() {
        var layers by mutableIntStateOf(2)
        opens(android = 30, isRoot = false)
        activity.setContent { BackHandler(enabled = layers > 0) { layers-- } }
        backAndDraws()
        assertEquals(1, layers)
        screen.pause().stop()
        screen.start().resume()
        backAndDraws()
        assertEquals(0, layers)
        assertFalse(activity.isFinishing)
        back()
        assertTrue(activity.isFinishing)
    }

    private fun opens(
        android: Int,
        isRoot: Boolean,
    ) {
        shadowOf(activity).setIsTaskRoot(isRoot)
        activity.staysOnBack(android)
        screen.setup()
    }

    private fun backAndDraws() {
        back()
        compose.waitForIdle()
    }

    private fun back() {
        shadowOf(Looper.getMainLooper()).idle()
        activity.onBackPressedDispatcher.onBackPressed()
        shadowOf(Looper.getMainLooper()).idle()
    }
}
