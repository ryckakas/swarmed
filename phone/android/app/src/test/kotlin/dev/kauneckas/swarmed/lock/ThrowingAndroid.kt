package dev.kauneckas.swarmed.lock

import android.app.Instrumentation.ActivityResult
import android.content.Intent
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import androidx.test.runner.intent.IntentStubber
import androidx.test.runner.intent.IntentStubberRegistry
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowBiometricPrompt
import java.util.concurrent.Executor

/**
 * An Android that throws as an app has it ask who the user is, by either way that [asksOver] has, for as
 * long as a test says so. After that it is as any other.
 */
internal object ThrowingAndroid : IntentStubber {
    var isSo = false

    /** How often it was to ask. */
    var times = 0
        private set

    /** The phone is such a one from now on, for as long as this [does] something. */
    fun isThere(does: () -> Unit) {
        isSo = true
        times = 0
        IntentStubberRegistry.load(this)
        try {
            does()
        } finally {
            isSo = false
            IntentStubberRegistry.reset()
        }
    }

    /** The screen for the PIN, the one other screen that the app opens here. */
    override fun getActivityResultForIntent(intent: Intent): ActivityResult? {
        isAsked()
        return null
    }

    private fun isAsked() {
        times++
        if (isSo) throw SecurityException("not for this app")
    }

    @Implements(BiometricPrompt::class)
    class Dialog : ShadowBiometricPrompt() {
        @Implementation
        public override fun authenticate(
            ends: CancellationSignal,
            on: Executor,
            hears: BiometricPrompt.AuthenticationCallback,
        ) {
            isAsked()
            super.authenticate(ends, on, hears)
        }
    }
}
