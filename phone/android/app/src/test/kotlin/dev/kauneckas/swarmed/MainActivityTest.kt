package dev.kauneckas.swarmed

import android.content.ClipData
import android.content.Intent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onRoot
import androidx.core.net.toUri
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class MainActivityTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    @Config(qualifiers = "notnight")
    fun `opens where a code is scanned or pasted, in light`() {
        compose.assertOn("Pair with a host")
        assertEquals(Color(0xfff1e8ee), background())
    }

    @Test
    @Config(qualifiers = "night")
    fun `opens where a code is scanned or pasted, in dark`() {
        compose.assertOn("Pair with a host")
        assertEquals(Color(0xff1a1420), background())
    }

    @Test
    fun `without a pairing Back is the system's, which leaves the app`() {
        assertFalse(compose.activity.onBackPressedDispatcher.hasEnabledCallbacks())
    }

    private fun background(): Color = compose.onRoot().captureToImage().toPixelMap()[0, 0]
}

/** Any app may open this one, with whatever it likes in the intent. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class OpenedByAnotherAppTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val app = ApplicationProvider.getApplicationContext<ScriptedApp>()
    private val opens =
        Intent(app, MainActivity::class.java)
            .setAction(Intent.ACTION_VIEW)
            .setData("swarmed://pair/$A_CODE".toUri())
            .putExtra(Intent.EXTRA_TEXT, A_CODE)
            .putExtra("code", A_CODE)
            // As the app's own notices have it, for another activity.
            .putExtra("host", "0123")
            .putExtra("session", 12L)
            .apply { clipData = ClipData.newPlainText("", A_CODE) }

    @Test
    fun `an address, a text and extras in the intent change nothing`() {
        ActivityScenario.launch<MainActivity>(opens).use { scenario ->
            assertNothingHappened()
            scenario.onActivity { it.startActivity(opens.addFlags(TO_THE_SAME_ONE)) }
            assertNothingHappened()
        }
    }

    @Test
    fun `nor do they open it while it is locked`() {
        app.locked.turnsOn(app)
        ActivityScenario.launch<MainActivity>(opens).use { scenario ->
            assertNothingHappened()
            assertFalse(app.lock.inUse.value)
            scenario.onActivity { it.startActivity(opens.addFlags(TO_THE_SAME_ONE)) }
            assertNothingHappened()
            assertFalse(app.lock.inUse.value)
        }
    }

    private fun assertNothingHappened() {
        compose.waitForIdle()
        assertNull(app.pairer.step.value)
        assertNull(app.pressed.value)
        assertEquals(emptyList<String>(), app.hosts.log)
        assertEquals(0, app.scanner.scans)
    }

    private companion object {
        const val TO_THE_SAME_ONE = Intent.FLAG_ACTIVITY_SINGLE_TOP
    }
}
