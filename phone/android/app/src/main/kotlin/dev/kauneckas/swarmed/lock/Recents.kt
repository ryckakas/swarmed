package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.os.Build
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.annotation.ChecksSdkIntAtLeast

/**
 * Whether the list of recent apps shows what this activity had on it, as whoever holds the phone can
 * see that without a proof.
 *
 * Before Android 13 there is only a flag that also keeps the user from taking a screenshot. Set as the
 * app leaves, it could come too late for the picture. So it is there for as long as that [isHidden].
 */
internal fun Activity.hidesInRecents(
    isHidden: Boolean,
    android: Int = Build.VERSION.SDK_INT,
) {
    when {
        hidesThePictureAlone(android) -> setRecentsScreenshotEnabled(!isHidden)
        isHidden -> window.addFlags(FLAG_SECURE)
        else -> window.clearFlags(FLAG_SECURE)
    }
}

/** Whether this [android] can hide the picture and still let the user take screenshots. */
@ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
internal fun hidesThePictureAlone(android: Int = Build.VERSION.SDK_INT): Boolean =
    android >= Build.VERSION_CODES.TIRAMISU
