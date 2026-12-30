package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.os.Build
import android.view.WindowManager.LayoutParams.FLAG_SECURE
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
 * windows have the first alone ([setsOthers]).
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
    window.decorView.setTag(R.id.done_by_the_lock, null)
}

/** Whether this [android] can hide the picture and still let the user take screenshots. */
@ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
internal fun hidesThePictureAlone(android: Int = Build.VERSION.SDK_INT): Boolean =
    android >= Build.VERSION_CODES.TIRAMISU
