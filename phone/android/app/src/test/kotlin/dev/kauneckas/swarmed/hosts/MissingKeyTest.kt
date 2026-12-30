package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.PairFailed
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/**
 * What a try to pair does while the key that encrypts those of all hosts is not found. Android 10 and 11
 * say so also where it is there and the Keystore is only not reached: to make one then costs every other
 * host its own.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class MissingKeyTest : StartsHosts() {
    private val rack = MadeUpCode(3)

    @Before
    fun `as on Android 10 and 11`() {
        safe.missingIsCertain = false
    }

    /** What there may be of a host that has a key to lose as the phone pairs with another. */
    private val withAKey: Map<String, suspend TestScope.() -> Started> =
        mapOf(
            "it is paired" to { Started(this).also { it.pairs(studio) } },
            "nobody knows how its try ended" to {
                Started(this).also { it.tries(studio).failed(PairFailed.TryAgain) }
            },
            "its try goes on" to { Started(this).also { it.tries(studio) } },
            "a newer app wrote its file" to {
                Started(this).pairs(studio)
                studio.isOfANewerApp()
                Started(this)
            },
        )

    /** The same where nobody can lose one. */
    private val withoutAKey: Map<String, suspend TestScope.() -> Started> =
        mapOf(
            "the phone is new" to { Started(this) },
            "it is the one host, and is paired again" to {
                Started(this).pairs(mac)
                safe.findsKey = false
                Started(this)
            },
            "it is the one host, and a newer app wrote its file" to {
                Started(this).pairs(mac)
                mac.isOfANewerApp()
                Started(this)
            },
            "the other one said that the phone is not paired" to {
                Started(this).also {
                    it.pairs(studio)
                    it.rust.links
                        .single()
                        .says(revoked)
                    runCurrent()
                }
            },
            "the user removed the other one" to {
                Started(this).also {
                    it.pairs(studio)
                    assertTrue(it.hosts.unpair(studio.id()))
                }
            },
        )

    @Test
    fun `where another host may have a key none is made, and the same code goes a moment later`() {
        for ((what, begins) in withAKey) {
            runTest {
                val app = begins()
                assertNotFound(what, app, mac)
                assertTrue(what, app.hosts.ready(mac) is Ready.Go)
                assertEquals(what, 0, safe.keysMade)
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `where the files cannot be listed another host may have a key too`() =
        started { app ->
            folder.writeText("in the way")
            assertNotFound("no list", app, mac)
        }

    @Test
    fun `where no other host has a key one is made`() {
        for ((what, begins) in withoutAKey) {
            runTest {
                val app = begins()
                val made = safe.keysMade
                safe.findsKey = false
                val attempt = app.tries(mac)
                assertEquals(what, made + 1, safe.keysMade)
                assertTrue(what, attempt.paired() is Saved.Yes)
                assertArrayEquals(what, attempt.key(), keyAtNextStart(mac))
                folder.deleteRecursively()
            }
        }
    }

    /** As since Android 12, where nothing was changed. */
    @Test
    fun `where it is certain that there is none one is made, whatever there is of others`() {
        safe.missingIsCertain = true
        for ((what, begins) in withAKey + withoutAKey) {
            runTest {
                val app = begins()
                val made = safe.keysMade
                safe.findsKey = false
                assertTrue(what, app.hosts.ready(mac) is Ready.Go)
                assertEquals(what, made + 1, safe.keysMade)
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `two hosts keep their keys as a third is paired, and as one of them is paired again`() =
        started { first ->
            val keys = listOf(studio, mac).associateWith { first.keyOnceItPairs(it) }
            for (code in listOf(rack, studio)) assertNotFound("$code", Started(this), code)

            val app = Started(this)
            assertNotFound("before the code goes", app, rack)
            val third = app.keyOnceItPairs(rack)
            assertEquals(0, safe.keysMade)
            for ((code, key) in keys + (rack to third)) {
                assertArrayEquals(key, keyAtNextStart(code))
            }
        }

    @Test
    fun `a host whose own key was read already needs no other`() =
        started { first ->
            first.pairs(studio)
            val key = first.keyOnceItPairs(mac)
            val app = Started(this)
            safe.findsKey = false
            assertArrayEquals(key, app.tries(mac).key())
            assertEquals(0, safe.keysMade)
        }

    @Test
    fun `a key that is there and does not encrypt is not one that is not found`() =
        started { app ->
            app.pairs(studio)
            safe.seals = false
            assertSame(Ready.KeyNotKept, app.hosts.ready(mac))
        }

    @Test
    fun `with the user's yes the old key is used if it is found by then, and nobody loses one`() =
        started { app ->
            val key = app.keyOnceItPairs(studio)
            assertNotFound("before the yes", app, mac)
            assertTrue(app.hosts.ready(mac, mayLoseOthers = true) is Ready.Go)
            assertEquals(0, safe.keysMade)
            assertArrayEquals(key, keyAtNextStart(studio))
        }

    /** Their files still have a key each then, which would count as one to lose. */
    @Test
    fun `with the user's yes a key is made, and the others are paired again without a question`() =
        started { first ->
            val old = listOf(studio, mac).associateWith { first.keyOnceItPairs(it) }
            safe.opens = false
            Started(this).tries(mac).failed(PairFailed.TryAgain)
            safe.opens = true
            val keys = entries().flatMap { listOfNotNull(it.key, it.askedKey) }
            assertEquals("one has that of a try too", 3, keys.size)

            val app = Started(this)
            assertNotFound("before the yes", app, rack)
            safe.findsKey = false
            val attempt = (app.hosts.ready(rack, mayLoseOthers = true) as Ready.Go).attempt
            assertEquals(1, safe.keysMade)
            assertTrue(attempt.paired() is Saved.Yes)

            for (code in old.keys) assertNull("it is lost", keyAtNextStart(code))
            val next = Started(this)
            val anew = old.keys.associateWith { next.keyOnceItPairs(it) }
            assertEquals("the new key does for all", 1, safe.keysMade)
            for ((code, key) in anew + (rack to attempt.key())) {
                assertArrayEquals(key, keyAtNextStart(code))
            }
        }

    /** That nothing comes of a try with the host of [code] but the word that the key is not found. */
    private suspend fun assertNotFound(
        what: String,
        app: Started,
        code: MadeUpCode,
    ) {
        val files = files()
        val made = safe.keysMade
        val phones = app.rust.phones.size
        val calls = app.rust.calls.toList()
        safe.findsKey = false
        assertSame(what, Ready.KeyNotFound, app.hosts.ready(code))
        safe.findsKey = true
        assertEquals("$what: no file is another", files, files())
        assertEquals("$what: no key is made", made, safe.keysMade)
        assertEquals("$what: no phone is made", phones, app.rust.phones.size)
        assertEquals("$what: nobody is called", calls, app.rust.calls)
    }

    private fun files(): Map<String, String> =
        folder.walk().filter(File::isFile).associate { it.name to it.readText() }

    private fun MadeUpCode.isOfANewerApp() {
        val file = File(folder, folder.fileOf(this))
        file.writeText(file.readText().replace("\"format\":1", "\"format\":2"))
    }

    private suspend fun Started.keyOnceItPairs(code: MadeUpCode): ByteArray {
        val attempt = tries(code)
        assertTrue(attempt.paired() is Saved.Yes)
        return attempt.key()
    }

    /** The phone's key for this host once the app has started anew, or null if it cannot be read. */
    private suspend fun TestScope.keyAtNextStart(code: MadeUpCode): ByteArray? {
        val app = Started(this)
        app.hosts.show(code.id())
        val shown = app.shown
        assertNotSame("the phone has it", Shown.Nobody, shown)
        if (shown is Shown.KeyUnreadable) return null
        val phone = app.rust.phones.single { it.isOpen }
        assertNotNull(phone.link)
        return phone.key
    }
}
