package dev.kauneckas.swarmed

import androidx.activity.compose.setContent
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasAnyChild
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performSemanticsAction
import androidx.core.view.WindowCompat
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** That what the app draws is right from its first frame on, and nothing flashes there. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class FirstFrameTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `no line says that there is more below where there is not`() {
        begins(words = 1)
        assertEquals(0, lines())
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        assertEquals(0, lines())
    }

    @Test
    fun `a line says from the first frame on that there is more, until the end is in sight`() {
        begins(words = 100)
        assertEquals(1, lines())
        compose.mainClock.autoAdvance = true
        val words = compose.onNode(hasScrollAction() and hasAnyChild(isHeading()))
        words.performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, FAR) }
        assertEquals(0, lines())
        words.performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, -FAR) }
        assertEquals(1, lines())
    }

    /** What is applied is drawn after that, in the same frame. */
    @Test
    fun `the signs in the system's bars suit another colour by the time that it is applied`() {
        val isDark = mutableStateOf(false)
        val applied = mutableListOf<Pair<Color, Boolean>>()
        compose.draw {
            val colour = if (isDark.value) Color.Black else Color.White
            MaterialTheme(lightColorScheme(background = colour)) {
                val around = colourAround(page = null, isSeen = false)
                SideEffect { applied += around to signsAreDark() }
            }
        }
        for (dark in listOf(true, false)) {
            isDark.value = dark
            compose.waitForIdle()
        }
        assertEquals(
            listOf(Color.White to true, Color.Black to false, Color.White to true),
            applied,
        )
    }

    /** Draws a page with so many [words], and stops after its first frame. */
    private fun begins(words: Int) {
        compose.draw { }
        compose.mainClock.autoAdvance = false
        compose.runOnUiThread {
            compose.activity.setContent { SwarmedTheme { Words(words) } }
        }
        // One frame at a time.
        compose.mainClock.advanceTimeUntil {
            compose.onAllNodes(isHeading()).fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Composable
    private fun Words(words: Int) =
        Page(heading = "A heading", picture = null) {
            repeat(words) { Body("Words") }
        }

    /** How many lines go over the page. */
    private fun lines(): Int {
        val drawn = compose.onRoot().captureToImage().toPixelMap()
        val line = Color(compose.activity.getColor(R.color.muted))
        val across = drawn.width / 4..drawn.width * 3 / 4
        val rows = (0 until drawn.height).filter { y -> across.all { x -> drawn[x, y] == line } }
        return rows.count { it - 1 !in rows }
    }

    private fun signsAreDark(): Boolean {
        val window = compose.activity.window
        return WindowCompat
            .getInsetsController(
                window,
                window.decorView,
            ).isAppearanceLightStatusBars
    }

    private companion object {
        /** Farther than any page is long. */
        const val FAR = 100_000f
    }
}
