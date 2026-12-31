package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.app.KeyguardManager
import android.content.Intent
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.annotation.StringRes
import dev.kauneckas.swarmed.R
import java.util.UUID

/** What a proof is asked for. */
internal enum class AsksFor(
    /** What Android's dialog has as its title. */
    @StringRes val title: Int,
) {
    Unlocking(R.string.lock_ask_unlock),
    TurningOff(R.string.lock_ask_turn_off),
}

/** What came of a dialog. */
internal sealed interface Answer {
    /** The user has shown Android who they are. */
    data object Proven : Answer

    /** The dialog closed without that, by the user or by Android, as when the phone goes dark. */
    data object Closed : Answer

    /** Android could not ask, or gave up. */
    data class Failed(
        /** Why, in Android's own words, if it has any. */
        val says: String?,
    ) : Answer
}

/** Has Android ask for a fingerprint, a face or the phone's PIN, over the activity that it is for. */
internal fun interface Asks {
    /**
     * Opens the dialog, and gives [answers] what comes of it, on the main thread: once, or never. It may
     * do so before this returns. What it returns ends the dialog as far as Android lets an app do that,
     * and what comes after that is to be passed over.
     */
    fun asks(
        what: AsksFor,
        answers: (Answer) -> Unit,
    ): () -> Unit
}

/**
 * What asks over this [screen]. Android has two ways, and neither does on every version:
 *
 * - **From Android 11 on, its dialog for biometrics** with the phone's PIN, pattern or password beside
 *   them. The system draws all of it, so the activity stays in front.
 * - **On Android 10, the system's own screen for the PIN,** which shows the fingerprint first where there
 *   is one. By the release notes of androidx.biometric the dialog of that version does not go on to the
 *   PIN on a phone without biometrics (b/170517889), and on others it says that the user cancelled when
 *   they did not (b/142740104).
 */
internal fun asksOver(
    screen: ComponentActivity,
    android: Int = Build.VERSION.SDK_INT,
): Asks = if (hasWholeDialog(android)) SystemDialog(screen) else PinScreen(screen)

@ChecksSdkIntAtLeast(api = Build.VERSION_CODES.R)
private fun hasWholeDialog(android: Int) = android >= Build.VERSION_CODES.R

@RequiresApi(Build.VERSION_CODES.R)
private class SystemDialog(
    private val screen: Activity,
) : Asks {
    /**
     * A weaker face unlock is enough here, as it is for the phone itself. It opens no key of the
     * Keystore, so what counts is that Android says yes. There is no button of the app's in it: Android
     * has the PIN in that place, and refuses a dialog with both.
     *
     * A face is seen without its owner doing anything. That opens the app, as it opens the phone. To turn
     * the lock off takes a press after it, so that nobody does it by a look alone.
     */
    override fun asks(
        what: AsksFor,
        answers: (Answer) -> Unit,
    ): () -> Unit {
        val ends = CancellationSignal()
        try {
            dialogFor(what).authenticate(ends, screen.mainExecutor, Hears(answers))
        } catch (expected: RuntimeException) {
            // Whatever the system's part of it throws. The app would end by it each time that it asks. If
            // the dialog is there all the same, what it says comes after this, and is passed over.
            answers(Answer.Failed(says = null))
        }
        return ends::cancel
    }

    private fun dialogFor(what: AsksFor): BiometricPrompt =
        BiometricPrompt
            .Builder(screen)
            .setTitle(screen.getString(what.title))
            .setAllowedAuthenticators(
                Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL,
            ).setConfirmationRequired(what != AsksFor.Unlocking)
            .build()
}

/** A finger that is not known ends nothing: Android says so itself, and goes on asking. */
private class Hears(
    private val answers: (Answer) -> Unit,
) : BiometricPrompt.AuthenticationCallback() {
    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) =
        answers(Answer.Proven)

    override fun onAuthenticationError(
        errorCode: Int,
        errString: CharSequence?,
    ) = answers(
        when (errorCode) {
            BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED,
            BiometricPrompt.BIOMETRIC_ERROR_CANCELED,
            -> Answer.Closed

            else -> Answer.Failed(errString?.toString()?.takeIf { it.isNotBlank() })
        },
    )
}

/**
 * It is an activity of the system's, so ours may stop behind it, and Android may even end the app. An
 * app cannot close it.
 */
private class PinScreen(
    private val screen: ComponentActivity,
) : Asks {
    override fun asks(
        what: AsksFor,
        answers: (Answer) -> Unit,
    ): () -> Unit {
        // By a name that no other has: a result that nobody took waits for whoever registers by the
        // same one, and an old proof would pass for a new one.
        val name = "unlock ${UUID.randomUUID()}"
        var opened: ActivityResultLauncher<Intent>? = null
        val launcher =
            screen.activityResultRegistry.register(name, StartActivityForResult()) {
                opened?.unregister()
                val isProven = it.resultCode == Activity.RESULT_OK
                answers(if (isProven) Answer.Proven else Answer.Closed)
            }
        opened = launcher
        if (!launcher.opens(what)) {
            launcher.unregister()
            answers(Answer.Failed(says = null))
        }
        return launcher::unregister
    }

    /** Android has no such screen where the phone has no screen lock. */
    private fun ActivityResultLauncher<Intent>.opens(what: AsksFor): Boolean =
        try {
            screenFor(what)?.let(::launch) != null
        } catch (expected: RuntimeException) {
            // There is no such screen after all, or the app may not open it.
            false
        }

    /** What Android has in its place has the faults on Android 10 that [asksOver] names. */
    @Suppress("DEPRECATION")
    private fun screenFor(what: AsksFor): Intent? =
        screen
            .getSystemService(KeyguardManager::class.java)
            .createConfirmDeviceCredentialIntent(screen.getString(what.title), null)
}

/**
 * The one dialog that is open, if there is one. What was ended, or had another opened in its place, is
 * not heard any more: a proof that was given for one thing never counts for another.
 */
internal class OneDialog {
    private class Opened(
        val what: AsksFor,
        var ends: () -> Unit = {},
    )

    private var open: Opened? = null

    /** What the open one asks for, or null without one. One that Android never answered counts too. */
    val isFor: AsksFor? get() = open?.what

    fun opens(
        by: Asks,
        what: AsksFor,
        answers: (Answer) -> Unit,
    ) {
        ends()
        val opened = Opened(what)
        open = opened
        opened.ends =
            by.asks(what) {
                if (open === opened) {
                    open = null
                    answers(it)
                }
            }
    }

    fun ends() {
        val was = open
        open = null
        was?.ends()
    }
}
