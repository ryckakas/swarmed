package dev.kauneckas.swarmed.pairing

import android.os.Bundle
import android.os.Parcel
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.paste
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog

/**
 * Android writes a screen's saved state to the disk, and other programs may read a log. So neither
 * has the code, the number, or anything of the host.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class NothingLeaksTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `no stage of a pairing saves or logs a code, a number or a relay`() {
        assertNothingSaved("Pair with a host")
        compose.paste(A_CODE)
        assertNothingSaved("Calling the host")
        ask().answer.complete(PairFailed.TryAgain)
        assertNothingSaved("The host cannot answer now")
        compose.press("Try the same code")
        ask().also { assertNothingSaved("Compare the number") }.answer.complete(Paired.Yes)
        assertNothingSaved("This phone is paired")
        for (line in ShadowLog.getLogs()) {
            assertEquals(
                emptyList<String>(),
                SECRETS.filter { it in "${line.msg}${line.throwable}" },
            )
        }
    }

    @Test
    fun `what a screen saves can be searched like this`() {
        val saved = Bundle().apply { putString("a", "before $A_CODE after") }
        assertTrue(saved.holds(A_CODE))
        assertFalse(saved.holds("4815"))
    }

    private fun ask(): ScriptedPairing {
        val hosts = compose.app.hosts
        val pairing = hosts.asks()
        hosts.hears = CompletableDeferred()
        compose.waitForIdle()
        return pairing
    }

    private fun assertNothingSaved(heading: String) {
        compose.waitForIdle()
        compose.assertOn(heading)
        val saved = Bundle()
        // As Android does it: once the screen is out of sight.
        val scenario = compose.activityRule.scenario
        scenario.moveToState(Lifecycle.State.CREATED)
        compose.runOnUiThread {
            InstrumentationRegistry
                .getInstrumentation()
                .callActivityOnSaveInstanceState(compose.activity, saved)
        }
        scenario.moveToState(Lifecycle.State.RESUMED)
        assertFalse(heading, saved.isEmpty)
        assertEquals(heading, emptyList<String>(), SECRETS.filter { saved.holds(it) })
    }

    /** Whether [text] is anywhere in the bytes that Android would keep. */
    private fun Bundle.holds(text: String): Boolean {
        val parcel = Parcel.obtain()
        try {
            parcel.writeBundle(this)
            val bytes = String(parcel.marshall(), Charsets.ISO_8859_1)
            return listOf(Charsets.UTF_8, Charsets.UTF_16LE)
                .any { String(text.toByteArray(it), Charsets.ISO_8859_1) in bytes }
        } finally {
            parcel.recycle()
        }
    }

    private companion object {
        val SECRETS = listOf(A_CODE, "4815", "relay-7.example")
    }
}
