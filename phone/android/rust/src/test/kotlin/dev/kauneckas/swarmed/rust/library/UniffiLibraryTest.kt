package dev.kauneckas.swarmed.rust.library

import android.content.ContextWrapper
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.Engine
import dev.kauneckas.swarmed.rust.generated.Family
import dev.kauneckas.swarmed.rust.generated.Lookup
import dev.kauneckas.swarmed.rust.generated.LookupException
import dev.kauneckas.swarmed.rust.generated.Trial
import dev.kauneckas.swarmed.rust.loadRust
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.ConcurrentHashMap
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/** Calls the library as it was built for this computer. */
class UniffiLibraryTest {
    private val rust: Rust = (loadRust(TestContext) as Loaded.Ready).rust

    @Test
    fun `is found by its name and says its version`() {
        assertTrue(rust.version, rust.version.matches(Regex("""\d+\.\d+\.\d+""")))
    }

    @Test
    fun `a key is the same after it was kept`() {
        val key = (rust.newKey() as KeyRead.Key).key
        val again = (rust.key(key.bytes()) as KeyRead.Key).key
        assertEquals(32, key.bytes().size)
        assertArrayEquals(key.bytes(), again.bytes())
        assertEquals(KeyRead.NotOne, rust.key(ByteArray(31)))
        assertEquals("PhoneKey", key.toString())
    }

    @Test
    fun `a host is where it was said to be, or says what is wrong`() {
        val host = nobody()
        assertArrayEquals(ID, host.id)
        assertEquals(listOf(NOBODY), host.relays)
        assertEquals("Host", host.toString())

        assertEquals(HostRead.BadId, rust.host(ByteArray(31), listOf(NOBODY)))
        assertEquals(HostRead.BadRelay, rust.host(ID, listOf("http://127.0.0.1:1/")))
        assertEquals(HostRead.NoRelay, rust.host(ID, emptyList()))
    }

    /** Whatever this version speaks: no host speaks 0, and none the highest number there is. */
    @Test
    fun `numbers say which of the two has to be updated`() {
        assertEquals(Fit.Apart(Side.Host), rust.fit(listOf(0u)))
        assertEquals(Fit.Apart(Side.Host), rust.fit(emptyList()))
        assertEquals(Fit.Apart(Side.App), rust.fit(listOf(UInt.MAX_VALUE)))
        val spoken = (1u..99u).filter { rust.fit(listOf(it)) !is Fit.Apart }
        assertEquals(Fit.Fits, rust.fit(spoken))
        assertEquals(Fit.Fits, rust.fit(listOf(spoken.max())))
        val next = spoken.max() + 1u
        assertEquals(Fit.Behind(Side.App), rust.fit(listOf(next, spoken.max())))
        assertEquals(Fit.Apart(Side.App), rust.fit(listOf(next + 1u, next)))
    }

    @Test
    fun `a code says which host shows it, or what it is instead`() {
        val code = (rust.code(CODE) as CodeRead.Read).code
        assertArrayEquals(ID, code.host.id)
        assertEquals(listOf(NOBODY), code.host.relays)
        assertEquals("Code", code.toString())

        assertEquals(CodeRead.Newer, rust.code("SWARMED2-A"))
        assertEquals(CodeRead.ForBrowser, rust.code("K7PQ3MWX"))
        assertEquals(CodeRead.NotOne, rust.code("nonsense"))
    }

    @Test
    fun `a panic says where it was and nothing else, and the next call goes on`() =
        soon {
            val engine = Engine.start()
            repeat(2) {
                val broke = runCatching { engine.tries(Trial.PANICS) }.exceptionOrNull()
                val place = (broke as Broken).told().place
                assertTrue(place, place.matches(Regex("""\w+\.rs:\d+""")))
                assertEquals("place=$place", broke.message)
            }
        }

    @Test
    fun `a call that is cancelled ends in Rust`() =
        soon {
            val engine = Engine.start()
            val call = launch { engine.tries(Trial.WAITS) }
            until { engine.openCalls() == 1u }
            call.cancelAndJoin()
            until { engine.openCalls() == 0u }
        }

    @Test
    fun `a link tries on without a host, and after its end every call still answers`() =
        soon {
            val kept = phone().keep(nobody())
            val press = Press("0123456789abcdef", "run")
            val call = Request.call("anything", "{}".toByteArray()).withPress(press)
            kept.standing.first { it is Standing.Reaching && it.why != null }
            assertEquals(AskFailed.NotSent, kept.ask(call))

            kept.rest()
            kept.standing.first { it == Standing.Reaching(null) }
            assertEquals(AskFailed.NotSent, kept.ask(call))
            kept.tryNow()
            kept.end()
            kept.end()
            kept.tryNow()
            kept.rest()
            assertEquals(listOf(Standing.Stopped), kept.standing.toList())
            assertEquals(emptyList<RelaysTold>(), kept.relays.toList())
            assertEquals(AskFailed.NotSent, kept.ask(call))
            assertEquals(AskFailed.NotSent, kept.ask(Request.listing()))
            assertEquals(listOf(AskFailed.NotSent), kept.events.toList())
            assertEquals(CameOf.NotSent, kept.cameOf(press))
            assertEquals("Asked(NotSent)", kept.pushStanding().toString())
            assertEquals("Asked(NotSent)", kept.pushRegister(registration(KEY)).toString())
            assertEquals("Asked(NotSent)", kept.pushEnd().toString())
            assertEquals("Asked(NotSent)", kept.pushTry().toString())
        }

    @Test
    fun `a key for pushes that is none is a bug of the app's`() =
        soon {
            val kept = phone().keep(nobody())
            val told = kept.pushRegister(registration("no key"))
            assertEquals("Asked(Broke(place=Kept.pushRegister))", told.toString())
            kept.end()
        }

    @Test
    fun `a push says what is in it, and one that cannot be read that something waits`() {
        assertEquals(Pushed.Sample, rust.pushed(push("sample")))
        assertEquals(Pushed.SomethingWaits, rust.pushed("no push".toByteArray()))
        assertEquals(Pushed.Unknown, rust.pushed(push("later")))
    }

    @Test
    fun `whoever listens to a link hears that it ends`() =
        soon {
            val kept = phone().keep(nobody())
            val heard = mutableListOf<Standing>()
            val listens =
                launch {
                    kept.standing.collect {
                        heard += it
                        if (heard.size == 1) kept.end()
                    }
                }
            listens.join()
            assertEquals(Standing.Reaching(null), heard.first())
            assertEquals(Standing.Stopped, heard.last())
        }

    @Test
    fun `whoever waits for other relays goes on until the link ends`() =
        soon {
            val kept = phone().keep(nobody())
            val told = async { kept.relays.toList() }
            assertNull("the host said nothing", withTimeoutOrNull(200.milliseconds) { told.join() })
            kept.end()
            assertEquals(emptyList<RelaysTold>(), told.await())
        }

    @Test
    fun `a phone that is closed ends its link, and can keep another`() =
        soon {
            val phone = phone()
            val before = phone.keep(nobody())
            phone.close()
            phone.close()
            assertEquals(listOf(Standing.Stopped), before.standing.toList())

            val after = phone.keep(nobody())
            assertEquals(Standing.Reaching(null), after.standing.first())
            after.end()
        }

    @Test
    fun `a phone that unpairs ends its link, and says so where no host confirmed it`() =
        soon {
            val phone = phone()
            val kept = phone.keep(nobody())
            assertEquals(Unpaired.NotConfirmed, phone.unpair(nobody()))
            assertEquals(listOf(Standing.Stopped), kept.standing.toList())
        }

    @Test
    fun `a relay's name is looked up in Kotlin, for both kinds of address`() =
        soon {
            val names = FindsNone()
            val kept = phone(UniffiRust("0", Engine.start(), names)).keep(named())
            until { names.asked == bothKinds }
            kept.end()
        }

    /** The first thing that a link does is to look up its relay, so that shows when it begins. */
    @Test
    fun `a link that begins at rest does nothing before it is tried`() =
        soon {
            val names = FindsNone()
            val phone = phone(UniffiRust("0", Engine.start(), names))
            val kept = phone.keep(named(), atRest = true)
            assertEquals(Standing.Reaching(null), kept.standing.first())
            delay(500.milliseconds)
            assertEquals(emptySet<Pair<String, Family>>(), names.asked)
            kept.tryNow()
            until { names.asked == bothKinds }
            kept.end()
        }

    /** It looks up the relay as a link does, so that shows when it begins. */
    @Test
    fun `a host is told of an address while the link rests, one at a time and until it is ended`() =
        soon {
            val names = FindsNone { awaitCancellation() }
            val phone = phone(UniffiRust("0", Engine.start(), names))
            val kept = phone.keep(named(), atRest = true)
            val told = kept.pushRegisterAtRest(registration(KEY))
            until { names.asked == bothKinds }
            val another = kept.pushRegisterAtRest(registration(KEY))
            assertEquals("Asked(NotSent)", another.answered().toString())
            val waits = async { told.answered() }
            assertNull("it goes on", withTimeoutOrNull(200.milliseconds) { waits.join() })
            told.end()
            told.end()
            assertEquals("Asked(NotSent)", waits.await().toString())
            assertEquals("the answer stays", "Asked(NotSent)", told.answered().toString())
            assertEquals("the link rests on", Standing.Reaching(null), kept.standing.first())

            kept.tryNow()
            val late = kept.pushRegisterAtRest(registration(KEY))
            assertEquals("it does not rest", "Asked(NotSent)", late.answered().toString())
            kept.end()
        }

    @Test
    fun `to tell a host at rest with a key that is none is a bug of the app's`() =
        soon {
            val told =
                phone()
                    .keep(
                        nobody(),
                        atRest = true,
                    ).pushRegisterAtRest(registration("no key"))
            assertTrue(told.answered().toString().startsWith("Asked(Broke("))
            told.end()
        }

    /** Notes what it is asked for. */
    private class FindsNone(
        private val finds: suspend () -> Unit = {},
    ) : Lookup {
        val asked: MutableSet<Pair<String, Family>> = ConcurrentHashMap.newKeySet()

        override suspend fun addresses(
            name: String,
            family: Family,
        ): List<ByteArray> {
            asked += name to family
            finds()
            throw LookupException.NotFound()
        }
    }

    private val bothKinds = setOf(Family.V4, Family.V6).map { "relay.invalid" to it }.toSet()

    private fun named(): Host =
        (rust.host(ID, listOf("https://relay.invalid/")) as HostRead.Found).host

    private fun phone(rust: Rust = this.rust): Phone =
        rust.phone((rust.newKey() as KeyRead.Key).key, "0.1.0")

    private fun push(what: String) = """{"push":"$what","protocol":1}""".toByteArray()

    private fun registration(key: String) =
        PushRegistration("https://push.example/a-phone", KEY, key, SECRET, emptySet())

    private fun nobody(): Host = (rust.host(ID, listOf(NOBODY)) as HostRead.Found).host

    private fun soon(test: suspend CoroutineScope.() -> Unit) =
        runBlocking { withTimeout(30.seconds, test) }

    private suspend fun until(holds: () -> Boolean) {
        while (!holds()) delay(5)
    }

    private companion object {
        /** A public key, which nobody on this computer has. */
        val ID = ByteArray(32) { if (it == 0) 0x58 else 0x66 }

        /** A relay that is not there: nothing listens on port 1. */
        const val NOBODY = "https://127.0.0.1:1/"

        /** The point that every key on P-256 begins from, which is a public key itself. */
        const val KEY =
            "BGsX0fLhLEJH-Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU"
        const val SECRET = "AAAAAAAAAAAAAAAAAAAAAA"

        /** What a host with that ID and that relay would show. */
        const val CODE =
            "SWARMED1-LBTGMZTGMZTGMZTGMZTGMZTGMZTGMZTGMZTGMZTGMZTGMZTGMZTKLJNFUWS2LJNFUWS2LJN" +
                "FUWS2LJNFUWS2LJNFUWS2LJNFUWS2LJLIOR2HA4Z2F4XTCMRXFYYC4MBOGE5DCLYAAA"
    }
}

/** Android's own answers to nothing here: only where classes are found is asked of it. */
internal object TestContext : ContextWrapper(null) {
    override fun getClassLoader(): ClassLoader = TestContext::class.java.classLoader!!
}
