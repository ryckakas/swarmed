package dev.kauneckas.swarmed.hosts

import android.app.Application
import android.os.Build.VERSION_CODES.BAKLAVA
import android.os.Build.VERSION_CODES.Q
import android.os.Build.VERSION_CODES.R
import android.os.Build.VERSION_CODES.S
import dev.kauneckas.swarmed.hosts.AndroidKeySafe.Key
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** When the app makes a key in the Keystore, and that none that is there is lost by it. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class AndroidKeySafeTest {
    private val secret = ByteArray(32) { it.toByte() }
    private val host = ByteArray(32) { 7 }
    private val keystore = StandInKeystore()

    @Test
    fun `a key that the Keystore did not say is there outlives a try to encrypt with it`() =
        keystore.isThere {
            val safe = AndroidKeySafe(Key.Hosts, missingIsCertain = false)
            val before = checkNotNull(safe.seal(secret, host))
            keystore.notReached = 1
            assertSame(Sealed.KeyNotFound, safe.sealWithKept(secret, host))
            assertEquals("it made none", 1, keystore.made)
            assertEquals(1, safe.keysMade)
            assertArrayEquals(secret, safe.open(before, host))

            val after = safe.sealWithKept(secret, host) as Sealed.With
            assertArrayEquals(secret, safe.open(after.bytes, host))
            assertNull("for no other host", safe.open(after.bytes, ByteArray(32)))
            assertEquals(1, keystore.made)
        }

    /** What [AndroidKeySafe.sealWithKept] is there for: the Keystore is back as the key is made. */
    @Test
    fun `where a key may be made the old one is gone, and all that it has encrypted`() =
        keystore.isThere {
            val safe = AndroidKeySafe(Key.Hosts, missingIsCertain = false)
            val before = checkNotNull(safe.seal(secret, host))
            keystore.notReached = 1
            val after = checkNotNull(safe.seal(secret, host))
            assertEquals(2, keystore.made)
            assertNull(safe.open(before, host))
            assertArrayEquals(secret, safe.open(after, host))
        }

    @Test
    fun `a key that is there and does not encrypt is not one that is not found`() =
        keystore.isThere {
            val safe = AndroidKeySafe(Key.Hosts, missingIsCertain = false)
            safe.seal(secret, host)
            keystore.breaks(Key.Hosts.alias)
            assertSame(Sealed.Not, safe.sealWithKept(secret, host))
            assertEquals(1, keystore.made)
        }

    @Test
    fun `that there is no key is certain since Android 12, and one is made then`() {
        for ((version, isCertain) in mapOf(Q to false, R to false, S to true, BAKLAVA to true)) {
            val own = StandInKeystore()
            onAndroid(version) {
                own.isThere {
                    val sealed = AndroidKeySafe(Key.Hosts).sealWithKept(secret, host)
                    assertEquals("$version", isCertain, sealed is Sealed.With)
                    assertEquals("$version", !isCertain, sealed is Sealed.KeyNotFound)
                }
            }
            assertEquals("$version", if (isCertain) 1 else 0, own.made)
            assertTrue("$version", isCertain == Key.Hosts.alias in own.keys)
        }
    }
}
