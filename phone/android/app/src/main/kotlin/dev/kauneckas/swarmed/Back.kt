package dev.kauneckas.swarmed

import android.os.Build
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback

/**
 * Has the app go behind what was open before it, as by Home, on Back with nothing open.
 *
 * An Android before 12 ends the activity then, and with it the host's page and what was typed there.
 * From 12 on Android has this by itself, with an animation that any callback of ours takes away: so
 * there is none.
 *
 * To be called before anything else that takes Back, since what came last is asked first.
 */
internal fun ComponentActivity.staysOnBack(android: Int = Build.VERSION.SDK_INT) {
    if (!endsOnBack(android)) return
    val back =
        object : OnBackPressedCallback(enabled = true) {
            override fun handleOnBackPressed() {
                if (goesBehind(
                        android,
                        isTaskRoot,
                    )
                ) {
                    moveTaskToBack(false)
                } else {
                    finishAfterTransition()
                }
            }
        }
    onBackPressedDispatcher.addCallback(back)
}

/**
 * Whether Back with nothing open has the app go behind, and not end, on this [android].
 *
 * Only as the [root][isRoot] of its task: another app may have opened ours over its own screen, which
 * Back has to lead to.
 */
internal fun goesBehind(
    android: Int,
    isRoot: Boolean,
): Boolean = endsOnBack(android) && isRoot

private fun endsOnBack(android: Int) = android < Build.VERSION_CODES.S
