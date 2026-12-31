package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.app.KeyguardManager
import android.content.Intent
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_WEAK
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Looper
import androidx.activity.ComponentActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowActivity.IntentForResult
import org.robolectric.shadows.ShadowBiometricPrompt
import java.util.concurrent.Executor

/** Which of Android's two ways asks, how each is asked, and what the app makes of its answers. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class AsksTest {
    private val controller = Robolectric.buildActivity(ComponentActivity::class.java).setup()
    private val screen: ComponentActivity = controller.get()
    private val keyguard = shadowOf(screen.getSystemService(KeyguardManager::class.java))
    private val heard = mutableListOf<Answer>()

    @Before
    fun hasScreenLock() = keyguard.setIsDeviceSecure(true)

    /** Ends the dialog that was opened last. */
    private var ends: () -> Unit = {}

    private fun asks(
        android: Int,
        what: AsksFor = AsksFor.Unlocking,
        answers: (Answer) -> Unit = { heard += it },
    ) {
        ends = asksOver(screen, android).asks(what, answers)
    }

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    /** The system's own screen that was opened, or null if none was. */
    private fun opened(): IntentForResult? = shadowOf(screen).nextStartedActivityForResult

    /** By its number, since the two intents are alike to Robolectric. */
    private fun ends(
        opened: IntentForResult,
        code: Int,
    ) {
        assertTrue(screen.activityResultRegistry.dispatchResult(opened.requestCode, code, null))
        idle()
    }

    @Test
    fun `from Android 11 on its dialog asks, and before that its screen for the PIN`() {
        for (android in 29..36) {
            ShadowBiometricPrompt.reset()
            asks(android)
            val hasDialog = ShadowBiometricPrompt.getCurrentPrompt() != null
            assertEquals("Android $android", android >= 30, hasDialog)
            assertEquals("Android $android", android < 30, opened() != null)
        }
    }

    @Test
    fun `the dialog takes a weaker face too, and the PIN in the place of a button`() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) throw AssertionError("it cannot say")
        val titles =
            mapOf(
                AsksFor.Unlocking to "Unlock Swarmed",
                AsksFor.TurningOff to "Turn off the app lock",
            )
        for ((what, title) in titles) {
            asks(android = 36, what)
            val prompt = checkNotNull(ShadowBiometricPrompt.getCurrentPrompt())
            assertEquals(title, prompt.title)
            assertEquals(BIOMETRIC_WEAK or DEVICE_CREDENTIAL, prompt.allowedAuthenticators)
            assertNull(prompt.negativeButtonText)
        }
    }

    /** That is a hint to Android, which has the last word. */
    @Test
    fun `a face alone opens the app, and a press is wanted to turn the lock off`() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) throw AssertionError("it cannot say")
        for ((what, wantsPress) in mapOf(AsksFor.Unlocking to false, AsksFor.TurningOff to true)) {
            asks(android = 36, what)
            val prompt = checkNotNull(ShadowBiometricPrompt.getCurrentPrompt())
            assertEquals("$what", wantsPress, prompt.isConfirmationRequired)
        }
    }

    @Test
    fun `the dialog's yes is a proof, and a finger that is not known ends nothing`() {
        asks(android = 36)
        ShadowBiometricPrompt.failCurrentSessionOnce()
        idle()
        assertEquals(emptyList<Answer>(), heard)
        ShadowBiometricPrompt.authenticateCurrentSessionSuccessfully()
        idle()
        assertEquals(listOf(Answer.Proven), heard)
    }

    @Test
    fun `a dialog that closes is no error, and any other end has Android's words`() {
        val ends =
            listOf(
                BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED to Answer.Closed,
                BiometricPrompt.BIOMETRIC_ERROR_CANCELED to Answer.Closed,
                BiometricPrompt.BIOMETRIC_ERROR_LOCKOUT to Answer.Failed(WORDS),
                BiometricPrompt.BIOMETRIC_ERROR_TIMEOUT to Answer.Failed(WORDS),
                BiometricPrompt.BIOMETRIC_ERROR_HW_UNAVAILABLE to Answer.Failed(WORDS),
                BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL to Answer.Failed(WORDS),
                BiometricPrompt.BIOMETRIC_ERROR_VENDOR to Answer.Failed(WORDS),
            )
        for ((code, answer) in ends) {
            heard.clear()
            asks(android = 36)
            ShadowBiometricPrompt.authenticateCurrentSessionWithError(code, WORDS)
            idle()
            assertEquals("$code", listOf(answer), heard)
        }
        heard.clear()
        asks(android = 36)
        val code = BiometricPrompt.BIOMETRIC_ERROR_VENDOR
        ShadowBiometricPrompt.authenticateCurrentSessionWithError(code, " ")
        idle()
        assertEquals(listOf(Answer.Failed(null)), heard)
    }

    @Test
    fun `the app can end the dialog`() {
        asks(android = 36)
        ends()
        idle()
        assertEquals(listOf(Answer.Closed), heard)
    }

    @Test
    fun `the screen for the PIN says yes or was closed`() {
        val ends =
            mapOf(
                Activity.RESULT_OK to Answer.Proven,
                Activity.RESULT_CANCELED to Answer.Closed,
                Activity.RESULT_FIRST_USER to Answer.Closed,
            )
        for ((code, answer) in ends) {
            heard.clear()
            asks(android = 29, AsksFor.TurningOff)
            val opened = checkNotNull(opened())
            val title = opened.intent.getCharSequenceExtra("android.app.extra.TITLE")
            assertEquals("Turn off the app lock", title)
            ends(opened, code)
            assertEquals("$code", listOf(answer), heard)
        }
    }

    @Test
    fun `what comes of a screen for the PIN goes to whoever opened that one`() {
        asks(android = 29)
        val old = checkNotNull(opened())
        ends()
        val others = mutableListOf<Answer>()
        asks(android = 29, AsksFor.TurningOff) { others += it }
        val new = checkNotNull(opened())
        ends(old, Activity.RESULT_OK)
        assertEquals("the first was given up", emptyList<Answer>(), heard)
        assertEquals("and is not the second's", emptyList<Answer>(), others)
        ends(new, Activity.RESULT_OK)
        assertEquals(listOf(Answer.Proven), others)
    }

    /** It can come before the activity is started again, and is not to wait for that. */
    @Test
    fun `an answer is heard while the activity is stopped`() {
        asks(android = 29)
        val opened = checkNotNull(opened())
        controller.pause().stop()
        ends(opened, Activity.RESULT_OK)
        assertEquals(listOf(Answer.Proven), heard)
    }

    @Test
    fun `without a screen lock there is no screen for the PIN`() {
        keyguard.setIsDeviceSecure(false)
        asks(android = 29)
        assertNull(opened())
        assertEquals(listOf(Answer.Failed(null)), heard)
    }

    @Test
    fun `where nothing on the phone opens that screen it is an answer too`() {
        shadowOf(screen.application).checkActivities(true)
        asks(android = 29)
        assertEquals(listOf(Answer.Failed(null)), heard)
        shadowOf(screen.application).checkActivities(false)
        asks(android = 29)
        assertNotNull(opened())
    }

    /** Else the app ends by it as it comes, and again each time that it is opened. */
    @Test
    @Config(shadows = [NoDialog::class])
    fun `a dialog that Android throws at is an answer, and not the end of the app`() {
        asks(android = 36)
        assertEquals(listOf(Answer.Failed(null)), heard)
        ends()
        idle()
        assertEquals("nothing comes after it", listOf(Answer.Failed(null)), heard)
    }

    @Test
    fun `so is a screen for the PIN that nobody may open`() {
        val refused = Robolectric.buildActivity(NoPinScreen::class.java).setup().get()
        ends = asksOver(refused, android = 29).asks(AsksFor.Unlocking) { heard += it }
        assertEquals(listOf(Answer.Failed(null)), heard)
        ends()
        idle()
        assertEquals("nothing comes after it", listOf(Answer.Failed(null)), heard)
    }

    /** Android's dialog on a phone that has none for this app, whatever the reason. */
    @Implements(BiometricPrompt::class)
    class NoDialog {
        @Implementation
        fun authenticate(
            ends: CancellationSignal,
            on: Executor,
            hears: BiometricPrompt.AuthenticationCallback,
        ): Unit = throw SecurityException("not for $hears on $on, nor $ends")
    }

    /** A screen of the app that may not open the system's own. */
    class NoPinScreen : ComponentActivity() {
        @Deprecated("As the one that it takes the place of.")
        override fun startActivityForResult(
            intent: Intent,
            requestCode: Int,
            options: Bundle?,
        ): Unit = throw SecurityException("not $intent")
    }

    private companion object {
        const val WORDS = "Words of Android's own."
    }
}
