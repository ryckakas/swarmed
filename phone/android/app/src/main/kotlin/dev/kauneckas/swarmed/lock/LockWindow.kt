package dev.kauneckas.swarmed.lock

import android.view.Window
import android.view.WindowManager
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN
import androidx.activity.ComponentActivity
import androidx.activity.ComponentDialog
import androidx.activity.addCallback
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.platform.ComposeView
import androidx.core.view.WindowCompat
import androidx.lifecycle.setViewTreeLifecycleOwner
import dev.kauneckas.swarmed.R

/**
 * A window as large as that of the activity, over all that the activity has open, with [content] in it.
 *
 * What is chosen from on a host's page, a date, the toolbar for selected text and its handles are windows
 * of Android's own. They lie above the app's window, so nothing that is drawn in there covers them. This
 * does, as Android puts the one that opens last above the others. Its own dialog that asks for the proof
 * comes up over all of them.
 *
 * To cover them is not enough: as the user comes back, Android may draw each of them before this. So they
 * are hidden as well ([setsOthers]), and this never is.
 *
 * It is no dialog of Compose's, as one of those opens only once there is a frame without it.
 */
internal class LockWindow(
    private val screen: ComponentActivity,
    content: @Composable () -> Unit,
) {
    private val dialog = ComponentDialog(screen, R.style.Theme_Swarmed)

    init {
        // Neither by a touch nor by Back, which does here what it does with nothing open in the app.
        dialog.setCancelable(false)
        dialog.onBackPressedDispatcher.addCallback {
            screen.onBackPressedDispatcher.onBackPressed()
        }
        val view = ComposeView(dialog.context)
        // A dialog does not hear that the app is behind, where nothing is to be drawn any more.
        view.setViewTreeLifecycleOwner(screen)
        dialog.setContentView(view)
        val window = checkNotNull(dialog.window) { "a dialog has one from the start" }
        view.setContent {
            window.SignsSuit()
            content()
        }
        window.decorView.setTag(R.id.is_the_lock, true)
        window.addFlags(FLAG_SECURE)
        WindowCompat.enableEdgeToEdge(window)
        window.setSoftInputMode(SOFT_INPUT_STATE_ALWAYS_HIDDEN)
        // After its content, with which it gets that of its theme.
        window.setWindowAnimations(0)
    }

    /** It is there from the next frame on, which is the first if the activity has drawn none. */
    fun opens() {
        try {
            if (!dialog.isShowing) dialog.show()
        } catch (_: WindowManager.BadTokenException) {
            // Android takes no window of an activity that is about to end. What is below is empty.
        }
    }

    fun goes() = dialog.dismiss()
}

/** The signs in the system's bars, dark on a light screen. Android has them by the window on top. */
@Composable
private fun Window.SignsSuit() {
    val isLight = !isSystemInDarkTheme()
    SideEffect {
        WindowCompat.getInsetsController(this, decorView).apply {
            isAppearanceLightStatusBars = isLight
            isAppearanceLightNavigationBars = isLight
        }
    }
}
