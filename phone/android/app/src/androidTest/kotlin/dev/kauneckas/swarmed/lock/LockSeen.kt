package dev.kauneckas.swarmed.lock

import android.os.SystemClock
import androidx.test.runner.lifecycle.ActivityLifecycleCallback
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.page.onMain
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import java.security.KeyStore
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds

/**
 * What the app's [lock] went through since this was made, and how long after that each was. A test that
 * only knows that the app did not open cannot say whether the lock never decided, asked by what the
 * phone's key said, or gave that key up.
 */
internal class LockSeen(
    private val lock: AppLock,
) {
    private val begun = SystemClock.elapsedRealtime()
    private val now get() = (SystemClock.elapsedRealtime() - begun).milliseconds
    private val keyFrom = keyIsFrom()

    /** All below on Android's main thread. */
    private val said = mutableListOf<String>()
    private var came = Duration.ZERO
    private var askedAfter: Duration? = null
    private var asks = 0

    /** The last there is before the lock hears of it, which may be long before the app is seen. */
    private val screens =
        ActivityLifecycleCallback { screen, stage ->
            if (screen is MainActivity && (stage == Stage.CREATED || stage == Stage.RESTARTED)) {
                came = now
                askedAfter = null
                notes("the app comes")
            }
        }

    init {
        // The runner's own holds it only weakly.
        onMain { ActivityLifecycleMonitorRegistry.getInstance().addLifecycleCallback(screens) }
        CoroutineScope(Dispatchers.Main.immediate).launch {
            lock.stands.collect {
                if (it is LockStands.Asking && askedAfter == null) {
                    askedAfter = now - came
                    asks++
                }
                notes("$it")
            }
        }
    }

    /** Each time that the app came counts once. */
    val asked get() = onMain { asks }

    /** Whether the app opens, once the lock has decided. */
    fun opens(): Boolean {
        val decided = runCatching { until("it decides") { stands() != LockStands.Looking } }
        check(decided.isSuccess) { "the lock never decided, and went through: $this" }
        return stands() == LockStands.Open
    }

    /**
     * Whether the lock asked for no other reason than that it had heard nothing in time. It goes by an
     * answer at once, so it asked no sooner than it does without one. And the key, asked again right now,
     * says that the unlock counts, and is the one that was there: a lost one is made anew, and that is a
     * reason to ask.
     */
    fun gaveUpTheKey(): Boolean {
        val before = now
        val says = UnlockKey().looks()
        val waited =
            onMain {
                notes("the key says $says within ${now - before}")
                askedAfter
            }
        return waited != null && waited >= AppLock.LONGEST_LOOK &&
            says == KeySays.Usable && keyIsFrom() == keyFrom
    }

    private fun stands() = onMain { lock.stands.value }

    private fun keyIsFrom() =
        KeyStore.getInstance(AndroidKeySafe.STORE).run {
            load(null)
            getCreationDate(UnlockKey.ALIAS)
        }

    private fun notes(what: String) {
        said += "$what at $now"
    }

    override fun toString() = onMain { said.joinToString() }
}
