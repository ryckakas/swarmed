package dev.kauneckas.swarmed

import android.view.ViewGroup
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The room that a host's page has in the window. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class PageFrameTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var page = Rect.Zero

    @Test
    fun `the page has all of the window but for the system's bars and the keyboard`() {
        draws(above = {})
        assertEquals(window(top = TOP, bottom = BAR), page)
        hasInsets(keyboard = KEYBOARD)
        assertEquals(window(top = TOP, bottom = KEYBOARD), page)
    }

    @Test
    fun `what is above the page is under the status bar, and the page begins right after it`() {
        draws(above = {
            val height = with(LocalDensity.current) { STRIP.toDp() }
            Box(Modifier.fillMaxWidth().height(height))
        })
        assertEquals(window(top = TOP + STRIP, bottom = BAR), page)
        hasInsets(keyboard = KEYBOARD)
        assertEquals(window(top = TOP + STRIP, bottom = KEYBOARD), page)
    }

    private fun draws(above: @Composable () -> Unit) {
        compose.runOnUiThread {
            compose.activity.setContent {
                PageFrame(Color.Red, above) {
                    Box(Modifier.fillMaxSize().onGloballyPositioned { page = it.boundsInRoot() })
                }
            }
        }
        compose.waitForIdle()
        hasInsets(keyboard = 0)
    }

    private fun hasInsets(keyboard: Int) {
        val bars = Insets.of(0, TOP, 0, BAR)
        val insets =
            WindowInsetsCompat
                .Builder()
                .setInsets(WindowInsetsCompat.Type.systemBars(), bars)
                .setInsets(WindowInsetsCompat.Type.ime(), Insets.of(0, 0, 0, keyboard))
                .build()
        compose.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(content(), insets) }
        compose.waitForIdle()
    }

    private fun content(): ViewGroup = compose.activity.findViewById(android.R.id.content)

    private fun window(
        top: Int,
        bottom: Int,
    ): Rect {
        val (width, height) = content().run { width.toFloat() to height.toFloat() }
        return Rect(0f, top.toFloat(), width, height - bottom)
    }

    private companion object {
        const val TOP = 24
        const val BAR = 48
        const val KEYBOARD = 200
        const val STRIP = 40
    }
}
