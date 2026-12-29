package dev.kauneckas.swarmed.page

import android.content.Context
import android.os.SystemClock
import android.view.KeyEvent
import android.view.KeyEvent.KEYCODE_DPAD_CENTER
import android.view.KeyEvent.KEYCODE_ENTER
import android.view.KeyEvent.KEYCODE_NUMPAD_ENTER
import android.view.KeyEvent.KEYCODE_SPACE
import android.view.MotionEvent
import android.view.MotionEvent.ACTION_CANCEL
import android.view.MotionEvent.ACTION_UP
import android.view.ViewTreeObserver
import android.webkit.WebView
import kotlin.time.Duration.Companion.milliseconds

/**
 * Which touches and which presses of a key are meant for a page: those of a finger that went down once
 * the page had been in sight, and in its place, for [GUARD].
 *
 * A page comes into sight right where the user has just touched something else, such as the name of its
 * host, and its "Allow" may be there. Neither that finger nor the second half of a double tap may press
 * it. **This is the one place that sees to it,** for whatever led to the page.
 *
 * The same goes for a page that moves, as when a line of the app's comes above it or goes: what is under
 * the finger then is not what the user saw there.
 *
 * By when a finger went down, and not by when it is lifted: one that rests on the glass until the page
 * is there was put down for something else. A second finger beside it counts as that one does.
 *
 * **A key that [presses] counts as a finger does,** since Enter on the name of a host leads to its page
 * too, where a button may have the focus. One that is held comes again and again, by the time when it
 * went down. That the page moves is no matter for a key: it goes to what has the focus, wherever that
 * is, and what is being typed must not lose a space. All other keys go through, Back among them.
 *
 * TalkBack's double tap is neither touch nor key: it presses what has TalkBack's own focus, which it has
 * read out before. So it goes by nothing in here.
 */
internal class Touches(
    private val now: () -> Long = SystemClock::uptimeMillis,
    /** Gives a touch to the page. */
    private val page: (MotionEvent) -> Boolean,
) {
    private var from = NEVER

    /** The same for keys, which a page that moves does not put off. */
    private var keysFrom = NEVER
    private var top: Int? = null

    /** Whether a finger is down for the page. */
    private var isTouched = false

    /** Whether the page is in sight. As it goes, a finger that is still down does nothing any more. */
    fun isSeen(isSeen: Boolean) {
        if (!isSeen) {
            from = NEVER
            keysFrom = NEVER
            ends()
        } else if (from == NEVER) {
            begins()
            keysFrom = from
        }
    }

    /** Where the page begins in the window. Its height alone moves nothing, as the keyboard comes. */
    fun isAt(top: Int) {
        if (top == this.top) return
        this.top = top
        if (from != NEVER) {
            begins()
            ends()
        }
    }

    /** One that is not meant ends here: true keeps it from whatever is beneath the page, too. */
    fun comes(touch: MotionEvent): Boolean {
        if (touch.downTime < from) return true
        isTouched = touch.actionMasked != ACTION_UP && touch.actionMasked != ACTION_CANCEL
        return page(touch)
    }

    /** Whether this [key] is not meant for the page, nor for whatever is beneath it. */
    fun keepsOut(key: KeyEvent): Boolean = key.keyCode in presses && key.downTime < keysFrom

    private fun begins() {
        from = now() + GUARD.inWholeMilliseconds
    }

    private fun ends() {
        if (!isTouched) return
        isTouched = false
        val over = MotionEvent.obtain(now(), now(), ACTION_CANCEL, 0f, 0f, 0)
        page(over)
        over.recycle()
    }

    companion object {
        /** Longer than the two halves of a double tap are apart, which Android has at 300 ms. */
        val GUARD = 500.milliseconds
        private const val NEVER = Long.MAX_VALUE

        /** Those that press what has the focus: `KeyEvent.isConfirmKey`, which is not for apps. */
        private val presses =
            setOf(KEYCODE_DPAD_CENTER, KEYCODE_ENTER, KEYCODE_NUMPAD_ENTER, KEYCODE_SPACE)
    }
}

/** The WebView of a page, which gets only the touches and keys that are meant for that. */
internal class TouchedWeb(
    screen: Context,
) : WebView(screen) {
    private val touches = Touches { super.dispatchTouchEvent(it) }

    /**
     * Compose says so too when it has moved a view, and that may be while the window is drawn already:
     * a listener for what comes before the drawing would miss it.
     */
    private val moves =
        ViewTreeObserver.OnGlobalLayoutListener {
            touches.isAt(IntArray(2).also(::getLocationInWindow)[1])
        }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        viewTreeObserver.addOnGlobalLayoutListener(moves)
    }

    override fun onDetachedFromWindow() {
        viewTreeObserver.removeOnGlobalLayoutListener(moves)
        super.onDetachedFromWindow()
    }

    fun isSeen(isSeen: Boolean) = touches.isSeen(isSeen)

    override fun dispatchTouchEvent(touch: MotionEvent): Boolean = touches.comes(touch)

    override fun dispatchKeyEvent(key: KeyEvent): Boolean =
        touches.keepsOut(key) || super.dispatchKeyEvent(key)
}
