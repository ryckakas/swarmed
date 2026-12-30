package dev.kauneckas.swarmed.pairing

import android.os.Bundle
import android.os.Parcel
import androidx.lifecycle.Lifecycle
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.page.DraftsDisk
import dev.kauneckas.swarmed.page.ScriptedPage
import dev.kauneckas.swarmed.paste
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog

/**
 * Android writes a screen's saved state to the disk, and other programs may read a log. So neither
 * has the code, the number, anything of the host, or what the user typed.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class NothingLeaksTest : ShowsHosts() {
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
        assertNotLogged(SECRETS)
    }

    /** Robolectric has no Keystore, so here it is kept nowhere, which is said in the log. */
    @Test
    fun `what is typed on a page is neither saved nor logged, also where it cannot be kept`() {
        shows(studio)
        draws(studio, "#ffffff")
        page(studio).says(ScriptedPage.draft("1/message/12", "Please water the roses"))
        val drafts = checkNotNull(compose.app.pages.alive.value.shown).ui.drafts
        compose.waitUntil { drafts.disk.keeps.value == DraftsDisk.Keeps.No }
        val typed = listOf("roses", "1/message/12")
        val saved = saved()
        assertEquals(emptyList<String>(), typed.filter { saved.holds(it) })
        assertNotLogged(typed)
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
        val saved = saved()
        assertFalse(heading, saved.isEmpty)
        assertEquals(heading, emptyList<String>(), SECRETS.filter { saved.holds(it) })
    }

    private fun assertNotLogged(secrets: List<String>) {
        for (line in ShadowLog.getLogs()) {
            val said = "${line.msg}${line.throwable}"
            assertEquals(emptyList<String>(), secrets.filter { it in said })
        }
    }

    private fun saved(): Bundle {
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
        return saved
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
