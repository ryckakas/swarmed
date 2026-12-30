package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.os.Build
import android.view.WindowManager
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.inspector.WindowInspector
import androidx.annotation.ChecksSdkIntAtLeast
import dev.kauneckas.swarmed.R

/**
 * Has Android give nobody what is in this activity's own window, by its two ways and for two reasons:
 *
 * - **While the app [isClosed]** Android would still give the phone's assistant what each view has in it,
 *   whether or not that is drawn, and a host's page is one. It does not for a window that is secure.
 * - **While the recent apps are to have no picture** ([hidesPicture]), as whoever holds the phone sees
 *   those without a proof. Before Android 13 only a secure window does that, of which the user can take no
 *   screenshot either. Made so as the app leaves, it could come too late for the picture. So it is
 *   for as long as the lock is on.
 *
 * One flag has both reasons before Android 13. So it is only ever set here, by both. The app's other
 * windows have the first alone ([restKeepsToItself]).
 */
internal fun Activity.keepsToItself(
    isClosed: Boolean,
    hidesPicture: Boolean,
    android: Int = Build.VERSION.SDK_INT,
) {
    val hasOwnWay = hidesThePictureAlone(android)
    if (hasOwnWay) setRecentsScreenshotEnabled(!hidesPicture)
    val isSecure = isClosed || (hidesPicture && !hasOwnWay)
    window.setFlags(if (isSecure) FLAG_SECURE else 0, FLAG_SECURE)
    // From here on it goes by these reasons, also if it was behind as the app closed.
    window.decorView.setTag(R.id.secure_while_locked, false)
}

/**
 * The same for every other window that the app has open, while it [isClosed]. What is chosen from on a
 * host's page and the toolbar for selected text are windows of Android's own, and nobody tells the app
 * of them.
 *
 * It takes back only what it did itself, by the mark on each: a window can be secure for a reason of its
 * own.
 */
internal fun WindowManager.restKeepsToItself(isClosed: Boolean) {
    for (window in WindowInspector.getGlobalWindowViews()) {
        val its = window.layoutParams as WindowManager.LayoutParams
        val isByLock = window.getTag(R.id.secure_while_locked) == true
        val changes = if (isClosed) its.flags and FLAG_SECURE == 0 else isByLock
        if (!changes) continue
        window.setTag(R.id.secure_while_locked, isClosed)
        its.flags = if (isClosed) its.flags or FLAG_SECURE else its.flags and FLAG_SECURE.inv()
        try {
            updateViewLayout(window, its)
        } catch (_: IllegalArgumentException) {
            // Android has taken it away meanwhile. The others are still to be told.
        }
    }
}

/** Whether this [android] can hide the picture and still let the user take screenshots. */
@ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
internal fun hidesThePictureAlone(android: Int = Build.VERSION.SDK_INT): Boolean =
    android >= Build.VERSION_CODES.TIRAMISU
