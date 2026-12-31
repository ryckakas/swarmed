package dev.kauneckas.swarmed.lock

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.runner.Description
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
 * - **The switch's file is as it was before any test runs,** so a run may break off at any time. The app
 *   reads it once in each start, and goes by what it read.
 */
class LockIsOff : RunListener() {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp

    override fun testRunStarted(description: Description) {
        val file = app.switchFile
        file.staysAsItWas {
            // The app would write to it by itself, once there is a PIN, for some of what can be in there.
            file.delete()
            check(SwitchFile(file).turns(isOn = false)) { "the lock's switch is not kept" }
            val isOn =
                runBlocking(Dispatchers.Main) {
                    app.lock.switch.reads()
                    app.lock.switch.isOn
                }
            check(isOn == false) { "the app has read its lock's switch before" }
        }
    }
}

/** Where the app keeps its lock's switch. */
internal val SwarmedApp.switchFile get() = File(noBackupFilesDir, "lock")

/** Whatever [does] writes to this file is gone after it, also where there was no file. */
internal fun File.staysAsItWas(does: () -> Unit) {
    val was = if (exists()) readBytes() else null
    try {
        does()
    } finally {
        if (was == null) delete() else writeBytes(was)
    }
}
