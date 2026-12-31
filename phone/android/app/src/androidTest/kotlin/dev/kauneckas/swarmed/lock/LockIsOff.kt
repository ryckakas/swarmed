package dev.kauneckas.swarmed.lock

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.runner.Description
import org.junit.runner.Result
import org.junit.runner.notification.RunListener
import java.io.File

/**
 * Has the app's lock be off for all tests on a device. On a phone with a screen lock each of them would
 * else wait at Android's dialog for ever.
 *
 * - **No test has to ask for it,** and none can forget it: the manifest beside this names it to the
 *   runner, which has it here before the first test of each run.
 * - **The app has read its switch before there is a screen.** So it is open from the first moment on, and
 *   the lock's own window is never in the way of what a test puts on the screen.
 * - **What the switch was before comes back at the end.** Until then it lies beside it. If a run breaks
 *   off, that is still there, and phone/device-test.sh or the next run puts it back.
 */
class LockIsOff : RunListener() {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val switch = File(app.noBackupFilesDir, "lock")

    /** Empty where there was no switch yet. */
    private val before = File(app.noBackupFilesDir, "lock-before-the-tests")

    override fun testRunStarted(description: Description) {
        // One that is there is of a run that broke off, and the switch is what that made of it.
        if (!before.exists()) {
            if (switch.exists()) switch.copyTo(before) else before.createNewFile()
        }
        check(SwitchFile(switch).turns(isOn = false)) { "the lock's switch is not kept" }
        runBlocking(Dispatchers.Main) { app.lock.switch.reads() }
    }

    override fun testRunFinished(result: Result) {
        if (before.length() > 0) {
            check(before.renameTo(switch)) { "the lock's switch does not come back" }
        } else {
            switch.delete()
            before.delete()
        }
    }
}
