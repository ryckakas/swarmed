package dev.kauneckas.swarmed.lock

import android.app.KeyguardManager
import dev.kauneckas.swarmed.hosts.StandInKeystore
import dev.kauneckas.swarmed.lock.LockStands.Asking
import dev.kauneckas.swarmed.lock.LockStands.Open
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowSystemClock
import java.io.File
import java.time.Duration

/** The lock as the app has it, over Android's own clock and its word on the screen lock. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class OwnLockTest {
    private val app = RuntimeEnvironment.getApplication()
    private val keyguard = shadowOf(app.getSystemService(KeyguardManager::class.java))
    private val keystore = StandInKeystore()
    private val asks = ScriptedAsks()

    /** The app from its start on, which the user comes to. */
    private fun started(does: AppLock.() -> Unit) =
        keystore.isThere {
            val scope = CoroutineScope(Dispatchers.Main.immediate)
            AppLock.of(app, Beside(), scope).apply { comesBack() }.does()
        }

    private fun AppLock.comesBack() {
        comes()
        resumes(asks)
    }

    private fun AppLock.isAwayAsleep(time: Duration) {
        leaves()
        ShadowSystemClock.simulateDeepSleep(time)
        comesBack()
    }

    @Test
    fun `it asks once after the install, and time goes on while the phone sleeps`() {
        keyguard.setIsDeviceSecure(true)
        started {
            assertEquals("nobody can tell a new app from a lost key", Asking(), stands.value)
            asks.dialogs.single().answers(Answer.Proven)
            keystore.isUnlocked = false
            isAwayAsleep(Duration.ofMinutes(5))
            assertEquals(Open, stands.value)
            isAwayAsleep(Duration.ofMinutes(5).plusMillis(1))
            assertEquals(Asking(), stands.value)
        }
        keystore.isUnlocked = true
        started { assertEquals("the phone was just unlocked", Open, stands.value) }
        assertEquals(1, keystore.made)
    }

    @Test
    fun `without a screen lock it is open, and makes no key`() {
        keyguard.setIsDeviceSecure(false)
        started { assertEquals(Open, stands.value) }
        assertEquals(0, keystore.made)
    }

    @Test
    fun `its switch is where Android takes nothing into a backup`() {
        keyguard.setIsDeviceSecure(true)
        started {
            asks.dialogs.single().answers(Answer.Proven)
            turnOff()
            asks.dialogs.last().answers(Answer.Proven)
        }
        assertTrue(File(app.noBackupFilesDir, "lock").isFile)
        started { assertEquals(Open, stands.value) }
    }
}
