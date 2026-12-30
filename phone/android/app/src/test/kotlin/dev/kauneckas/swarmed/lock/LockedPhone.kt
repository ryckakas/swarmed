package dev.kauneckas.swarmed.lock

import android.app.Application
import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import java.io.File
import kotlin.time.Duration.Companion.milliseconds

/**
 * What the lock of a whole app goes by: a phone that says what a test does. The clock is Android's own,
 * and so is what asks.
 *
 * **The lock is off until a test turns it on,** as most of them are about what comes behind it.
 */
class LockedPhone(
    private val isOn: Boolean = false,
) {
    internal var key = KeySays.NotProven
    internal var hasScreenLock: Boolean? = true

    /** How often somebody looked at the key. */
    internal var looksAtKey = 0
        private set
    internal val beside = Beside()

    /** The lock of this [app], from one start of it on. */
    internal fun lock(app: Application): AppLock {
        val scope = CoroutineScope(Dispatchers.Main.immediate)
        return AppLock(
            switch = LockSwitch(switch(app).apply { turns(isOn) }, beside, scope),
            key = { key.also { looksAtKey++ } },
            screenLock = { hasScreenLock },
            clock = { SystemClock.elapsedRealtime().milliseconds },
            beside = beside,
            scope = scope,
        )
    }

    /** Has the lock be on. It counts for an app that nobody came to yet. */
    internal fun turnsOn(app: Application) {
        check(switch(app).turns(isOn = true)) { "it is not kept" }
    }

    private fun switch(app: Application) = SwitchFile(File(app.noBackupFilesDir, "lock"))
}
