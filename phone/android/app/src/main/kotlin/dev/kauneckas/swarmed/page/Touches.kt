package dev.kauneckas.swarmed.page

import android.content.Context
import android.os.SystemClock
import android.view.MotionEvent
import android.view.MotionEvent.ACTION_CANCEL
import android.view.MotionEvent.ACTION_UP
import android.webkit.WebView
import kotlin.time.Duration.Companion.milliseconds

/**
 * Which touches are meant for a page: those of a finger that went down once the page had been in sight
 * for [GUARD].
 *
 * A page comes into sight right where the user has just touched something else, such as the name of its
 * host, and its "Allow" may be there. Neither that finger nor the second half of a double tap may press
 * it. **This is the one place that sees to it,** for whatever led to the page.
 *
 * By when a finger went down, and not by when it is lifted: one that rests on the glass until the page
 * is there was put down for something else. A second finger beside it counts as that one does.
 */
internal class Touches(
    private val now: () -> Long = SystemClock::uptimeMillis,
    /** Gives a touch to the page. */
    private val page: (MotionEvent) -> Boolean,
) {
    private var from = NEVER

    /** Whether a finger is down for the page. */
    private var isTouched = false

    /** Whether the page is in sight. As it goes, a finger that is still down does nothing any more. */
    fun isSeen(isSeen: Boolean) {
        if (!isSeen) {
            from = NEVER
            ends()
        } else if (from == NEVER) {
            from = now() + GUARD.inWholeMilliseconds
        }
    }

    /** One that is not meant ends here: true keeps it from whatever is beneath the page, too. */
    fun comes(touch: MotionEvent): Boolean {
        if (touch.downTime < from) return true
        isTouched = touch.actionMasked != ACTION_UP && touch.actionMasked != ACTION_CANCEL
        return page(touch)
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
    }
}

/** The WebView of a page, which gets only the touches that are meant for that. */
internal class TouchedWeb(
    screen: Context,
) : WebView(screen) {
    private val touches = Touches { super.dispatchTouchEvent(it) }

    fun isSeen(isSeen: Boolean) = touches.isSeen(isSeen)

    override fun dispatchTouchEvent(touch: MotionEvent): Boolean = touches.comes(touch)
}
