package dev.kauneckas.swarmed.page

import android.view.KeyEvent
import android.view.KeyEvent.KEYCODE_A
import android.view.KeyEvent.KEYCODE_BACK
import android.view.KeyEvent.KEYCODE_DEL
import android.view.KeyEvent.KEYCODE_DPAD_CENTER
import android.view.KeyEvent.KEYCODE_DPAD_DOWN
import android.view.KeyEvent.KEYCODE_ENTER
import android.view.KeyEvent.KEYCODE_NUMPAD_ENTER
import android.view.KeyEvent.KEYCODE_SPACE
import android.view.KeyEvent.KEYCODE_TAB
import android.view.MotionEvent
import android.view.MotionEvent.ACTION_CANCEL
import android.view.MotionEvent.ACTION_DOWN
import android.view.MotionEvent.ACTION_MOVE
import android.view.MotionEvent.ACTION_POINTER_DOWN
import android.view.MotionEvent.ACTION_UP
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Which touches a page gets, by when it came into sight and when the finger went down. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class TouchesTest {
    private var now = 10_000L

    /** What the page got of all that was done on the glass. */
    private val got = mutableListOf<Int>()
    private val touches = Touches({ now }) { got.add(it.actionMasked) }

    @Test
    fun `a page that is not in sight gets nothing, nor one in its first half second`() {
        taps()
        touches.isSeen(true)
        taps()
        now += GUARD - 1
        taps()
        assertEquals(emptyList<Int>(), got)
        now += 1
        taps()
        assertEquals(TAP, got)
    }

    @Test
    fun `a finger that was down before that does nothing until it is lifted`() {
        val chose = now - 50
        touches.isSeen(true)
        now += 5_000
        for (action in listOf(ACTION_MOVE, ACTION_POINTER_DOWN, ACTION_MOVE, ACTION_UP)) {
            does(action, since = chose)
        }
        assertEquals(emptyList<Int>(), got)
        taps()
        assertEquals(TAP, got)
    }

    @Test
    fun `each time that the page comes into sight is another, and to stay there is none`() {
        touches.isSeen(true)
        now += GUARD
        touches.isSeen(true)
        taps()
        assertEquals(TAP, got)
        touches.isSeen(false)
        touches.isSeen(true)
        taps()
        assertEquals("the same as the first time", TAP, got)
        now += GUARD
        taps()
        assertEquals(TAP + TAP, got)
    }

    @Test
    fun `a finger that is down as the page goes out of sight is over for it, and stays so`() {
        touches.isSeen(true)
        now += GUARD
        val down = now
        does(ACTION_DOWN, since = down)
        touches.isSeen(false)
        touches.isSeen(false)
        assertEquals(listOf(ACTION_DOWN, ACTION_CANCEL), got)
        touches.isSeen(true)
        now += GUARD
        does(ACTION_MOVE, since = down)
        does(ACTION_UP, since = down)
        assertEquals("told once", listOf(ACTION_DOWN, ACTION_CANCEL), got)
    }

    @Test
    fun `as the page moves its half second begins anew, and ends a finger that is down`() {
        touches.isSeen(true)
        touches.isAt(48)
        now += GUARD
        taps()
        assertEquals(TAP, got)
        val down = now
        does(ACTION_DOWN, since = down)
        now += 5_000
        touches.isAt(96)
        does(ACTION_UP, since = down)
        assertEquals(TAP + listOf(ACTION_DOWN, ACTION_CANCEL), got)
        got.clear()
        now += GUARD - 1
        taps()
        assertEquals(emptyList<Int>(), got)
        now += 1
        taps()
        assertEquals(TAP, got)
        touches.isAt(48)
        taps()
        assertEquals("back again is a move too", TAP, got)
    }

    @Test
    fun `a page that stays where it is loses nothing, and one that is not in sight moves unseen`() {
        touches.isAt(48)
        touches.isAt(96)
        now += GUARD
        taps()
        assertEquals("it is not in sight", emptyList<Int>(), got)
        touches.isSeen(true)
        touches.isAt(96)
        now += GUARD
        touches.isAt(96)
        taps()
        assertEquals(TAP, got)
    }

    @Test
    fun `a key that presses something is kept out until the page was in sight for half a second`() {
        for (key in PRESSES) {
            val page = Touches({ now }) { true }
            val chose = now
            assertTrue("not in sight", page.keepsOut(key, since = chose))
            page.isSeen(true)
            assertTrue("held since before", page.keepsOut(key, since = chose))
            now += GUARD - 1
            val second = now
            assertTrue("pressed twice", page.keepsOut(key, since = second))
            now += 5_000
            assertTrue("still held", page.keepsOut(key, since = chose))
            assertTrue("lifted late", page.keepsOut(key, since = second))
            assertFalse(page.keepsOut(key, since = now))
            page.isSeen(false)
            assertTrue("out of sight", page.keepsOut(key, since = now))
        }
    }

    @Test
    fun `no key is lost to a page that moves, and none that presses nothing ever`() {
        for (key in OTHERS) assertFalse("$key", touches.keepsOut(key, since = now))
        touches.isSeen(true)
        for (key in OTHERS) assertFalse("$key", touches.keepsOut(key, since = now))
        now += GUARD
        touches.isAt(48)
        touches.isAt(96)
        for (key in PRESSES + OTHERS) assertFalse("$key", touches.keepsOut(key, since = now))
        taps()
        assertEquals("a finger is another matter", emptyList<Int>(), got)
    }

    private fun Touches.keepsOut(
        key: Int,
        since: Long,
    ) = keepsOut(KeyEvent(since, now, KeyEvent.ACTION_DOWN, key, 0))

    private fun taps() {
        for (action in TAP) does(action, since = now)
    }

    /** What is beneath the page never gets it either. */
    private fun does(
        action: Int,
        since: Long,
    ) {
        val touch = MotionEvent.obtain(since, now, action, 1f, 1f, 0)
        assertTrue(touches.comes(touch))
        touch.recycle()
    }

    private companion object {
        val GUARD = Touches.GUARD.inWholeMilliseconds
        val TAP = listOf(ACTION_DOWN, ACTION_UP)
        val PRESSES =
            listOf(KEYCODE_ENTER, KEYCODE_NUMPAD_ENTER, KEYCODE_DPAD_CENTER, KEYCODE_SPACE)
        val OTHERS = listOf(KEYCODE_BACK, KEYCODE_TAB, KEYCODE_DPAD_DOWN, KEYCODE_DEL, KEYCODE_A)
    }
}
