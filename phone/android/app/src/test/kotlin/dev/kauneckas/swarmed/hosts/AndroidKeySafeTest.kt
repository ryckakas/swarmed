package dev.kauneckas.swarmed.hosts

import android.app.Application
import android.os.Build.VERSION_CODES.BAKLAVA
import android.os.Build.VERSION_CODES.Q
import android.os.Build.VERSION_CODES.R
import android.os.Build.VERSION_CODES.S
import android.os.Build.VERSION_CODES.UPSIDE_DOWN_CAKE
import dev.kauneckas.swarmed.hosts.AndroidKeySafe.Key
import dev.kauneckas.swarmed.hosts.StandInKeystore.At
import dev.kauneckas.swarmed.hosts.StandInKeystore.Away
import dev.kauneckas.swarmed.hosts.StandInKeystore.Companion.ALWAYS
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
            keystore.goes(Away.NotReached, times = 1)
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
            keystore.goes(Away.NotReached, times = 1)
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

    private fun AndroidKeySafe.seals(): ByteArray? = seal(secret, host)

    private fun AndroidKeySafe.sealsWithKept(): ByteArray? =
        (sealWithKept(secret, host) as? Sealed.With)?.bytes

    private fun safe(key: Key) = AndroidKeySafe(key, missingIsCertain = true)

    /** What was [sealed] at the same time opens, all of it, and by one new key. */
    private fun assertByOneKey(
        key: Key,
        sealed: List<ByteArray?>,
    ) {
        val opens = sealed.map { it != null && secret.contentEquals(safe(key).open(it, host)) }
        assertEquals("what opens", listOf(true, true), opens)
        assertEquals("keys that were made", 1, keystore.made)
    }

    /** Both find no key, unless one of them waits until the other has made it. */
    private fun assertOneIsMade(
        key: Key,
        one: () -> ByteArray?,
        other: () -> ByteArray?,
    ) = keystore.isThere {
        val both =
            TwoAtOnce(keystore) { at ->
                when (at) {
                    At.Looked -> was(At.Looked) > 0 || isAtLock
                    At.Broken, At.Makes -> true
                }
            }
        assertByOneKey(key, both.run(one, other))
    }

    @Test
    fun `two that encrypt at once with one safe make one key`() {
        val safe = safe(Key.Drafts)
        assertOneIsMade(Key.Drafts, { safe.seals() }, { safe.seals() })
        assertEquals(1, safe.keysMade)
    }

    @Test
    fun `two that encrypt at once with a safe each make one key`() =
        assertOneIsMade(
            Key.Drafts,
            { safe(Key.Drafts).seals() },
            { safe(Key.Drafts).seals() },
        )

    @Test
    fun `one that may always make a key and one that may not always make one, with one safe`() {
        val safe = safe(Key.Hosts)
        assertOneIsMade(Key.Hosts, { safe.seals() }, { safe.sealsWithKept() })
        assertEquals(1, safe.keysMade)
    }

    @Test
    fun `one that may always make a key and one that may not always make one, with a safe each`() =
        assertOneIsMade(
            Key.Hosts,
            { safe(Key.Hosts).seals() },
            { safe(Key.Hosts).sealsWithKept() },
        )

    /** Each has used the broken one by then. So who does not replace it has to wait for who does. */
    @Test
    fun `two that find at once that the key does not encrypt put one in its place`() =
        keystore.isThere {
            val safe = safe(Key.Drafts)
            keystore.breaks(Key.Drafts.alias)
            val both =
                TwoAtOnce(keystore) { at ->
                    when (at) {
                        At.Looked -> true
                        At.Broken -> was(At.Broken) > 0
                        At.Makes -> was(At.Looked) > 1 || isAtLock
                    }
                }
            assertByOneKey(Key.Drafts, both.run({ safe.seals() }, { safe.seals() }))
            assertEquals(1, safe.keysMade)
        }

    /** All that there is to ask a safe, with what it says where it cannot do it. */
    private val calls: Map<String, Pair<Any?, AndroidKeySafe.(ByteArray) -> Any?>> =
        mapOf(
            "open" to (null to { open(it, host) }),
            "seal" to (null to { seal(secret, host) }),
            "seal with what is kept" to (Sealed.Not to { sealWithKept(secret, host) }),
        )

    /** Each version, key and way to make a safe, once the app [has] the key or not. */
    private fun withEach(does: StandInKeystore.(String, AndroidKeySafe, Key) -> Unit) {
        for (version in listOf(Q, S, UPSIDE_DOWN_CAKE, BAKLAVA)) {
            for ((key, isCertain) in Key.entries.flatMap { listOf(it to true, it to false) }) {
                val own = StandInKeystore()
                val safe = AndroidKeySafe(key, isCertain)
                val what = "Android $version, $key, certain: $isCertain"
                onAndroid(version) { own.isThere { own.does(what, safe, key) } }
            }
        }
    }

    /**
     * Whenever in a call it goes, and however soon it is back. Where it is back at once, a second try
     * within the same call would make a key, and the old one would be gone.
     */
    @Test
    fun `without the Keystore's service nothing ends the app, and no key is lost by it`() {
        val whens = (0..2).flatMap { after -> listOf(1, 2, ALWAYS).map { after to it } }
        for ((call, says) in calls) {
            val (cannot, asks) = says
            for ((after, times) in whens) {
                withEach { which, safe, key ->
                    val what = "$call, $which, after $after, $times times"
                    val before = checkNotNull(safe.seal(secret, host))
                    val there = keys[key.alias]
                    goes(Away.NoService, after, times)
                    val came = safe.asks(before)
                    if (after == 0) assertSame(what, cannot, came)
                    isBack()
                    assertEquals("$what: it makes none", 1, made)
                    assertSame("$what: the old one is there", there, keys[key.alias])
                    assertArrayEquals(what, secret, safe.open(before, host))
                    assertArrayEquals(what, secret, safe.open(safe.seal(secret, host)!!, host))
                }
            }
        }
    }

    @Test
    fun `without the Keystore's service a key that was never made is not made either`() {
        for ((call, says) in calls) {
            for (times in listOf(1, ALWAYS)) {
                withEach { which, safe, _ ->
                    goes(Away.NoService, times = times)
                    assertSame("$call, $which", says.first, says.second(safe, ByteArray(60)))
                    assertEquals("$call, $which", 0, made)
                    isBack()
                    val sealed = checkNotNull(safe.seal(secret, host))
                    assertArrayEquals("$call, $which", secret, safe.open(sealed, host))
                }
            }
        }
    }
}
