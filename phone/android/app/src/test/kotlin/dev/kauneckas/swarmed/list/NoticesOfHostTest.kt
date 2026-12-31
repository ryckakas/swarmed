package dev.kauneckas.swarmed.list

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_DENIED
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.provider.Settings
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions.Companion.EXTRA_PERMISSIONS
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions.Companion.EXTRA_PERMISSION_GRANT_RESULTS
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.notices.HasNotices
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.rust.PushTried
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The switch in the screen of a host, with all that is behind it but Google and the host. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
internal class NoticesOfHostTest : HasNotices() {
    private val row get() = compose.onNode(isToggleable())
    private val asked get() = shadowOf(compose.activity).lastRequestedPermission

    private fun words(): String {
        compose.waitForIdle()
        return row
            .fetchSemanticsNode()
            .config[SemanticsProperties.Text]
            .last()
            .text
    }

    private fun isOff(host: KnownHost) = runBlocking { notices.turns(host.id, false) }

    private fun looksAt(host: KnownHost = studio) {
        opensList()
        compose.runOnUiThread { compose.app.list.look(host) }
        compose.waitForIdle()
    }

    private fun turns() {
        row.performScrollTo().performClick()
        compose.waitForIdle()
    }

    /** The user answers Android, which lets the app show notices or not after that. */
    private fun answers(isYes: Boolean) {
        val ask = checkNotNull(asked) { "Android was not asked" }
        shadowOf(screen.android).setNotificationsEnabled(isYes)
        if (isYes) shadowOf(compose.app).grantPermissions(SHOW)
        val answer =
            Intent()
                .putExtra(EXTRA_PERMISSIONS, arrayOf(SHOW))
                .putExtra(
                    EXTRA_PERMISSION_GRANT_RESULTS,
                    intArrayOf(if (isYes) PERMISSION_GRANTED else PERMISSION_DENIED),
                )
        compose.runOnUiThread {
            compose.activity.activityResultRegistry
                .dispatchResult(ask.requestCode, Activity.RESULT_OK, answer)
        }
        compose.waitForIdle()
    }

    @Test
    fun `Android asks as the user turns it on, and it is on after a yes`() {
        isOff(studio)
        isLinked(studio)
        looksAt()
        assertEquals("Off. This phone", words().take(15))
        assertNull(asked)
        turns()
        assertEquals(listOf(SHOW), asked.requestedPermissions.toList())
        assertEquals("not before the answer", "Off. This phone", words().take(15))
        answers(isYes = true)
        assertEquals("On. This phone tells you", words().take(24))
        assertEquals(0, host.registered?.off?.size)
        compose.onNodeWithText("Try").assertExists()

        shadowOf(compose.app).grantPermissions(SHOW)
        turns()
        assertEquals("Off. This phone", words().take(15))
        assertNull(host.registered)
        turns()
        assertEquals("On. This phone tells you", words().take(24))
    }

    @Test
    fun `after a no it says so, and leads to where the user can still say yes`() {
        isOff(studio)
        isLinked(studio)
        looksAt()
        turns()
        answers(isYes = false)
        assertEquals("Android does not let this app show notices.", words())
        compose.onNodeWithText("Try").assertDoesNotExist()
        compose.onNodeWithText("Open settings").performScrollTo().performClick()
        compose.waitForIdle()
        val opened = shadowOf(compose.activity).nextStartedActivity
        assertEquals(Settings.ACTION_APP_NOTIFICATION_SETTINGS, opened.action)
        assertEquals(compose.app.packageName, opened.getStringExtra(Settings.EXTRA_APP_PACKAGE))
        inSettings { shadowOf(screen.android).setNotificationsEnabled(true) }
        assertEquals("On. This phone tells you", words().take(24))
    }

    @Test
    fun `Try says what came of it, in the place of the words, until the next press`() {
        isLinked(studio)
        looksAt()
        val on = words()
        val came = CompletableDeferred<PushTried>()
        host.tried = { came.await() }
        val aloud = SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)
        assertFalse(aloud.matches(row.fetchSemanticsNode()))
        tries()
        compose.onNode(hasStateDescription("Trying")).assertExists()
        assertEquals(on, words())
        came.complete(PushTried.Sent)
        compose.mainClock.advanceTimeBy(1_500)
        assertEquals("Google has taken it.", words().take(20))
        assertTrue(aloud.matches(row.fetchSemanticsNode()))
        compose.onNode(hasStateDescription("Trying")).assertDoesNotExist()

        host.tried = { PushTried.NotReached }
        tries()
        assertEquals("Studio did not reach Google. Try again later.", words())
        turns()
        assertEquals("Off. This phone", words().take(15))
    }

    private fun tries() {
        compose.onNodeWithText("Try").performScrollTo().performClick()
        compose.waitForIdle()
    }

    @Test
    fun `what the phone could not keep is said, and the switch is where it was`() {
        isLinked(studio)
        looksAt()
        screen.disks.getValue(studio.id).isFull = true
        turns()
        assertEquals("It was not kept.", words().take(16))
        assertTrue(
            screen.disks
                .getValue(studio.id)
                .now.value.isOn,
        )
        screen.disks.getValue(studio.id).isFull = false
        turns()
        assertEquals("Off. This phone", words().take(15))
    }

    @Test
    fun `it is set up while the user looks on, and nothing on the screen moves`() {
        isOff(studio)
        isLinked(studio)
        val answer = compose.app.google.answers
        compose.app.google.answers = {}
        shadowOf(compose.app).grantPermissions(SHOW)
        looksAt()
        val before = places()
        turns()
        assertEquals("Setting up…", words())
        assertEquals(before, places())
        val asked =
            compose.app.google.log
                .last { it.startsWith("register") }
        runBlocking {
            val address = PushAddress("an address", "its key", "its secret")
            notices.hears.address(asked.split(' ')[1], address)
        }
        assertEquals("On. This phone tells you", words().take(24))
        assertEquals(before, places())
        compose.app.google.answers = answer
    }

    /** Where the row begins, and what is below it. */
    private fun places(): List<Float> =
        listOf(row, compose.onNodeWithText("Connected through a relay"))
            .map { it.fetchSemanticsNode().positionInRoot.y }

    @Test
    fun `each host has its own, and one that is not paired has none`() {
        isLinked(studio)
        isOff(mac)
        looksAt(mac)
        shadowOf(compose.app).grantPermissions(SHOW)
        turns()
        assertEquals("This is set up when Mac next connects.", words())
        looksAt(studio)
        assertEquals("On. This phone tells you", words().take(24))

        val gone = attic.copy(stands = Stands.NotPaired)
        compose.runOnUiThread { hosts.knows(gone) }
        looksAt(gone)
        assertEquals("Off. This phone", words().take(15))
        assertTrue(SemanticsProperties.Disabled in row.fetchSemanticsNode().config)
    }

    private companion object {
        const val SHOW = "android.permission.POST_NOTIFICATIONS"
    }
}
