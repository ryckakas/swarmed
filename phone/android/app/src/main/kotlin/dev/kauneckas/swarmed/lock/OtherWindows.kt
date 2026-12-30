package dev.kauneckas.swarmed.lock

import android.view.View
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.WindowManager.LayoutParams.TYPE_BASE_APPLICATION
import android.view.inspector.WindowInspector
import androidx.core.view.isInvisible
import androidx.core.view.isVisible
import dev.kauneckas.swarmed.R

/** What the lock did to a window that was not so by itself. */
private data class Done(
    val hid: Boolean = false,
    val madeSecure: Boolean = false,
)

/**
 * Every window that the app has open but the lock's, for the lock's two reasons. What is chosen from on a
 * host's page, a date and the toolbar for selected text are windows of Android's own, and nobody tells the
 * app of them.
 *
 * - **While they are [hidden]** none is drawn, or can be touched. As the user leaves, Android does that for
 *   the window of a screen alone, and lets it be drawn again only once the app was told that they are back.
 *   Any other it draws as soon as they are, before the lock's window can cover it. So those are hidden from
 *   when the user leaves until the app is open. The windows of screens are left to Android.
 * - **While they are [secure]** nobody else gets what is in them. The phone's assistant does so also where
 *   nothing is drawn. This includes a screen that is behind another one.
 *
 * It takes back only what it did itself, by the mark on each: a window can be hidden or secure for a
 * reason of its own.
 */
internal fun WindowManager.setsOthers(
    hidden: Boolean,
    secure: Boolean,
) {
    for (window in WindowInspector.getGlobalWindowViews()) {
        if (window.getTag(R.id.is_the_lock) == true) continue
        val before = window.getTag(R.id.done_by_the_lock) as Done? ?: Done()
        val hid = window.hides(hidden, before.hid)
        val madeSecure = secures(window, secure, before.madeSecure)
        window.setTag(R.id.done_by_the_lock, Done(hid, madeSecure))
    }
}

private fun View.hides(
    hidden: Boolean,
    byLock: Boolean,
): Boolean {
    val isScreen = (layoutParams as LayoutParams).type == TYPE_BASE_APPLICATION
    if (hidden && !isScreen && isVisible) {
        isInvisible = true
        return true
    }
    if (!hidden && byLock && isInvisible) isVisible = true
    return hidden && byLock
}

private fun WindowManager.secures(
    window: View,
    secure: Boolean,
    byLock: Boolean,
): Boolean {
    val its = window.layoutParams as LayoutParams
    val changes = if (secure) its.flags and FLAG_SECURE == 0 else byLock
    if (!changes) return secure && byLock
    its.flags = if (secure) its.flags or FLAG_SECURE else its.flags and FLAG_SECURE.inv()
    try {
        updateViewLayout(window, its)
    } catch (_: IllegalArgumentException) {
        // Android has taken it away meanwhile. The others are still to be told.
    }
    return secure
}
