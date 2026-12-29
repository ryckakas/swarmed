package dev.kauneckas.swarmed.page

import android.content.Context
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.MotionEvent.ACTION_CANCEL
import android.view.MotionEvent.ACTION_DOWN
import android.view.MotionEvent.ACTION_UP
import android.view.View
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.PageFrame
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.passes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.milliseconds

/** That the WebView of a page finds out by itself that it has moved, wherever that came from. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class TouchedWebTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val web by lazy { TouchedWeb(compose.activity) }

    /** What the page got of all that was done on the glass. */
    private val got = mutableListOf<Int>()
    private var above by mutableIntStateOf(0)
    private var below by mutableIntStateOf(0)

    @Before
    fun `the page is seen, for long enough`() {
        web.addView(Recorder(compose.activity), SIZE, SIZE)
        compose.runOnUiThread {
            compose.activity.setContent {
                PageFrame(Color.White, above = { Box(Modifier.height(above.dp)) }) {
                    AndroidView({ web }, Modifier.padding(bottom = below.dp).fillMaxSize())
                }
            }
        }
        compose.waitForIdle()
        web.isSeen(true)
        passes(GUARD)
        touches(ACTION_DOWN, ACTION_UP)
        assertEquals(TAP, got)
        got.clear()
    }

    @Test
    fun `whatever changes the height above it, it takes no touch for half a second`() {
        for (height in listOf(48, 120, 0)) {
            above = height
            compose.waitForIdle()
            touches(ACTION_DOWN, ACTION_UP)
            passes(GUARD - 50)
            touches(ACTION_DOWN, ACTION_UP)
            assertEquals("$height", emptyList<Int>(), got)
            passes(50)
            touches(ACTION_DOWN, ACTION_UP)
            assertEquals("$height", TAP, got)
            got.clear()
        }
    }

    @Test
    fun `a finger that is down as it moves presses nothing there`() {
        val down = SystemClock.uptimeMillis()
        touches(ACTION_DOWN)
        above = 48
        compose.waitForIdle()
        passes(GUARD)
        touches(ACTION_UP, since = down)
        assertEquals(listOf(ACTION_DOWN, ACTION_CANCEL), got)
    }

    @Test
    fun `a page that is as high as the keyboard leaves it loses no touch`() {
        val before = room()
        below = 200
        compose.waitForIdle()
        assertTrue("$before", room() < before)
        touches(ACTION_DOWN, ACTION_UP)
        assertEquals(TAP, got)
    }

    @Test
    fun `Enter that led to the page presses nothing there, however long it is held`() {
        web.isSeen(false)
        val chose = SystemClock.uptimeMillis()
        web.isSeen(true)
        assertFalse(gets(KeyEvent.KEYCODE_ENTER, since = chose))
        assertTrue(gets(KeyEvent.KEYCODE_TAB))
        passes(GUARD)
        assertFalse(gets(KeyEvent.KEYCODE_ENTER, since = chose))
        assertTrue(gets(KeyEvent.KEYCODE_ENTER))
    }

    /** By what is said back: without its own code a WebView does nothing with a key here. */
    private fun gets(
        key: Int,
        since: Long = SystemClock.uptimeMillis(),
    ): Boolean {
        val now = SystemClock.uptimeMillis()
        return !web.dispatchKeyEvent(KeyEvent(since, now, KeyEvent.ACTION_DOWN, key, 0))
    }

    /** Stands for the page's own content, which there is none of here. */
    private inner class Recorder(
        screen: Context,
    ) : View(screen) {
        override fun dispatchTouchEvent(touch: MotionEvent): Boolean = got.add(touch.actionMasked)
    }

    /** What Compose gives the page. Without its own code a WebView does not take on any size here. */
    private fun room() = (web.parent as View).height

    private fun passes(millis: Long) = compose.passes(millis.milliseconds)

    private fun touches(
        vararg actions: Int,
        since: Long = SystemClock.uptimeMillis(),
    ) {
        for (action in actions) {
            val touch = MotionEvent.obtain(since, SystemClock.uptimeMillis(), action, 1f, 1f, 0)
            web.dispatchTouchEvent(touch)
            touch.recycle()
        }
    }

    private companion object {
        val GUARD = Touches.GUARD.inWholeMilliseconds
        val TAP = listOf(ACTION_DOWN, ACTION_UP)
        const val SIZE = 10
    }
}
