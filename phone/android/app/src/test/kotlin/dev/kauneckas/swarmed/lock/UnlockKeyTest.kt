package dev.kauneckas.swarmed.lock

import android.os.Build
import android.os.Build.VERSION_CODES.BAKLAVA
import android.os.Build.VERSION_CODES.Q
import android.os.Build.VERSION_CODES.R
import android.os.Build.VERSION_CODES.S
import android.os.Build.VERSION_CODES.UPSIDE_DOWN_CAKE
import android.security.keystore.KeyProperties
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.StandInKeystore
import dev.kauneckas.swarmed.hosts.StandInKeystore.At
import dev.kauneckas.swarmed.hosts.StandInKeystore.Away
import dev.kauneckas.swarmed.hosts.onAndroid
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** What the lock's key tells the app, on each Android that says it in another way. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class UnlockKeyTest {
    private val alias = UnlockKey.ALIAS

    /** With a key that was made at an earlier start. */
    private fun withKey(does: StandInKeystore.(String, UnlockKey) -> Unit) =
        withoutKey { android, key ->
            assertEquals(android, KeySays.MadeAnew, key.looks())
            does(android, key)
        }

    private fun withoutKey(does: StandInKeystore.(String, UnlockKey) -> Unit) {
        for (version in listOf(Q, R, S, UPSIDE_DOWN_CAKE, BAKLAVA)) {
            val keystore = StandInKeystore()
            onAndroid(version) {
                keystore.isThere { keystore.does("Android $version", UnlockKey()) }
            }
        }
    }

    @Test
    fun `it is usable for as long as the unlock counts, and not after that`() =
        withKey { android, key ->
            assertEquals(android, KeySays.Usable, key.looks())
            isUnlocked = false
            assertEquals(android, KeySays.NotProven, key.looks())
            isUnlocked = true
            assertEquals(android, KeySays.Usable, key.looks())
            assertEquals("$android: it is the same one", 1, made)
        }

    @Test
    fun `it is asked for as one that wants a strong proof, five minutes ago at most`() =
        withKey { android, _ ->
            val spec = specs.getValue(alias)
            assertTrue(android, spec.isUserAuthenticationRequired)
            assertEquals(android, 300, spec.userAuthenticationValidityDurationSeconds)
            // Android 10 has no word for it, and means the same.
            if (Build.VERSION.SDK_INT >= R) {
                val by = KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL
                assertEquals(android, by, spec.userAuthenticationType)
            }
        }

    /** The phone was just unlocked in all of these, so the new key would work at once. */
    @Test
    fun `one that is gone or lost is made anew, and says so that one time`() {
        val losses: Map<String, StandInKeystore.() -> Unit> =
            mapOf(
                "gone" to { keys -= alias },
                "invalid" to { invalidates(alias) },
                "invalid at the look" to { invalidates(alias, atTheLook = true) },
                "broken" to { breaks(alias) },
            )
        for ((how, isLost) in losses) {
            withKey { android, key ->
                isLost()
                val before = keys[alias]
                assertEquals("$how, $android", KeySays.MadeAnew, key.looks())
                assertNotSame("$how, $android", before, keys[alias])
                assertEquals("$how, $android", KeySays.Usable, key.looks())
                assertEquals("$how, $android", 2, made)
            }
        }
    }

    @Test
    fun `where the Keystore is not there nobody can tell, and none is made`() =
        withKey { android, key ->
            val before = keys[alias]
            for (after in 0..1) {
                goes(Away.NoService, after)
                assertEquals("$android, $after", KeySays.CannotTell, key.looks())
            }
            isBack()
            assertSame(android, before, keys[alias])
            assertEquals(android, 1, made)
            assertEquals(android, KeySays.Usable, key.looks())
        }

    @Test
    fun `where none can be made nobody can tell either`() =
        withoutKey { android, key ->
            // The look for it is answered, and the making is not.
            goes(Away.NoService, after = 1)
            assertEquals(android, KeySays.CannotTell, key.looks())
            isBack()
            assertEquals(android, KeySays.MadeAnew, key.looks())
        }

    /** It would end the app at each start, and so lock its user out for good. */
    @Test
    fun `whatever else a phone's Keystore throws does not end the app`() =
        withKey { android, key ->
            comesTo = { throw SecurityException("words of the phone's maker") }
            assertEquals(android, KeySays.CannotTell, key.looks())
            comesTo = {}
            assertEquals(android, KeySays.Usable, key.looks())
        }

    @Test
    fun `the keys of the hosts and of unsent text know nothing of it`() =
        withKey { android, key ->
            val secret = ByteArray(32) { it.toByte() }
            val host = ByteArray(32) { 7 }
            for (kept in AndroidKeySafe.Key.entries) {
                val safe = AndroidKeySafe(kept, missingIsCertain = true)
                val sealed = checkNotNull(safe.seal(secret, host))
                assertFalse(android, specs.getValue(kept.alias).isUserAuthenticationRequired)
                isUnlocked = false
                invalidates(alias)
                assertArrayEquals("$android, $kept", secret, safe.open(sealed, host))
                key.looks()
                assertArrayEquals("$android, $kept", secret, safe.open(sealed, host))
                keys -= alias
                assertArrayEquals("$android, $kept", secret, safe.open(sealed, host))
            }
            assertFalse(android, alias in AndroidKeySafe.Key.entries.map { it.alias })
        }

    /** One look can be given up while it still goes on, and the next one comes. */
    @Test
    fun `two looks at once make one key`() {
        val keystore = StandInKeystore()
        val key = UnlockKey()
        val second = FutureTask(key::looks)
        keystore.comesTo = { at ->
            if (at == At.Makes) {
                val other = thread(isDaemon = true, block = second::run)
                val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(20)
                while (other.state != Thread.State.BLOCKED) {
                    if (System.nanoTime() > end) throw AssertionError("it did not wait")
                    Thread.sleep(1)
                }
            }
        }
        keystore.isThere {
            assertEquals(KeySays.MadeAnew, key.looks())
            assertEquals(KeySays.Usable, second.get(20, TimeUnit.SECONDS))
        }
        assertEquals(1, keystore.made)
    }

    @Test
    fun `the log has the kind of a failure and no word of it`() =
        withKey { _, key ->
            ShadowLog.clear()
            comesTo = { throw SecurityException("words of the phone's maker") }
            key.looks()
            val said = ShadowLog.getLogsForTag("Swarmed").single()
            assertEquals("The lock's key says nothing: SecurityException", said.msg)
            assertEquals(null, said.throwable)
        }
}
