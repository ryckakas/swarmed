package dev.kauneckas.swarmed.pairing

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.time.Duration.Companion.minutes

/**
 * A pairing from the code to the host's name, without a screen. Work begins at once here, as it does
 * on the thread that draws.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PairerTest {
    private val time = TestScope()
    private val broke = mutableListOf<Throwable>()
    private val scope =
        CoroutineScope(
            UnconfinedTestDispatcher(time.testScheduler) + SupervisorJob() +
                CoroutineExceptionHandler { _, error -> broke += error },
        )
    private val code = MadeUpCode(7)
    private val rust = ScriptedRust { if (it == SECRET) CodeRead.Read(code) else CodeRead.NotOne }
    private val hosts = ScriptedHosts()
    private val scanner = ScriptedScanner()
    private val inFront = MutableStateFlow(true)
    private val network = MutableStateFlow<Network>(Network.There(1))
    private val pairer =
        Pairer(rust, hosts, scanner, Watch(inFront, { network }, scope), "Pixel 9", scope)

    @Test
    fun `a scan leads to the number, the yes, and the name of the host`() {
        pairer.scan()
        assertTrue(pairer.opening.value)
        assertNull(pairer.step.value)

        scanner.says(Scanned.Text(SECRET))
        assertFalse(pairer.opening.value)
        assertSame(Step.Calling, pairer.step.value)

        val pairing = hosts.asks(number = "4815", hostName = "Studio")
        val shown = pairer.step.value as Step.Number
        assertEquals("4815", shown.number)
        assertEquals("Studio", shown.hostName)

        pairing.answer.complete(Paired.Yes)
        val naming = pairer.step.value as Step.Naming
        assertEquals("Studio", naming.name)
        naming.name = "Attic"
        naming.colour = HostColour.Green
        pairer.nameHost()

        assertNull(pairer.step.value)
        assertEquals("Attic", hosts.described?.name)
        assertEquals(HostColour.Green, hosts.described?.colour)
        val expected = listOf("ready", "pair as Pixel 9", "number came", "paired", "describe")
        assertEquals(expected, hosts.log)
    }

    /** The camera is another app, and behind it this one can be locked by the time that it has a code. */
    @Test
    fun `a code that comes while the app is not in use waits, and calls nobody before`() {
        val read = mutableListOf<String>()
        val reads = rust.reads
        rust.reads = { reads(it.also(read::add)) }
        pairer.scan()
        inFront.value = false
        scanner.says(Scanned.Text(SECRET))
        time.advanceTimeBy(10.minutes)
        assertEquals(emptyList<String>(), read + hosts.log)
        assertTrue("as if the camera was open still", pairer.opening.value)
        assertNull(pairer.step.value)

        inFront.value = true
        assertSame(Step.Calling, pairer.step.value)
        assertFalse(pairer.opening.value)
        assertEquals(listOf("ready", "pair as Pixel 9"), hosts.log)
    }

    @Test
    fun `a cancel before the app is in use again drops the code`() {
        pairer.scan()
        inFront.value = false
        scanner.says(Scanned.Text(SECRET))
        pairer.back()
        assertFalse(pairer.opening.value)
        inFront.value = true
        assertNull(pairer.step.value)
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `it calls at once whenever that may help, and never rests`() {
        paste()
        network.value = Network.There(2)
        assertEquals("it is calling anyway", listOf("ready", "pair as Pixel 9"), hosts.log)
        val pairing = hosts.asks()
        hosts.log.clear()
        inFront.value = false
        time.advanceTimeBy(1.minutes)
        assertEquals("the user is away", emptyList<String>(), hosts.log)
        inFront.value = true
        network.value = Network.None
        network.value = Network.There(3)
        assertEquals(listOf("try now", "try now"), hosts.log)
        pairing.answer.complete(Paired.Yes)
        hosts.log.clear()
        network.value = Network.There(4)
        assertEquals("it is over", emptyList<String>(), hosts.log)
    }

    @Test
    fun `a host that knows the phone asks nobody, and one that is new here gets a name`() {
        paste()
        hosts.hears.complete(Pair.Known)
        assertTrue(pairer.step.value is Step.Naming)
        assertEquals(listOf("ready", "pair as Pixel 9", "paired"), hosts.log)
    }

    @Test
    fun `a host that is there already keeps its name and is shown at once`() {
        hosts.known = ScriptedHosts.host("Attic", Stands.NotPaired)
        paste()
        hosts.asks().answer.complete(Paired.Yes)
        assertNull(pairer.step.value)
        assertEquals("paired", hosts.log.last())
    }

    @Test
    fun `every way a pairing fails has its ending, before the number and after it`() {
        for (why in failures) {
            for (afterNumber in listOf(false, true)) {
                hosts.log.clear()
                hosts.hears = CompletableDeferred()
                paste()
                if (afterNumber) hosts.asks().answer.complete(why) else hosts.hears.complete(why)

                val over = pairer.step.value as Step.Over
                val ending = over.ending as Ending.NotPaired
                assertEquals(why, ending.why)
                assertEquals(afterNumber, ending.afterNumber)
                assertEquals("$why", why !in final, over.canTryAgain)
                // The phone first, or the link of a host that is paired would be cut again.
                assertEquals(listOf("close", "failed: $why"), hosts.log.takeLast(2))
                assertEquals(1, hosts.log.count { it.startsWith("failed") || it == "paired" })
            }
        }
    }

    @Test
    fun `trying again takes the same code, and finds out about a yes`() {
        paste()
        hosts.asks().answer.complete(PairFailed.NotReached(Unreached.NoAnswer))
        hosts.hears = CompletableDeferred()

        pairer.tryAgain()
        assertSame(Step.Calling, pairer.step.value)
        hosts.hears.complete(Pair.Known)
        assertTrue(pairer.step.value is Step.Naming)
        assertEquals(2, hosts.codes.size)
        hosts.codes.forEach { assertSame(code, it) }
    }

    @Test
    fun `a key that cannot be kept calls nobody, and the same code goes on`() {
        hosts.notReady = Ready.KeyNotKept
        paste()
        assertSame(Ending.KeyNotKept, ending())
        assertEquals(listOf("ready"), hosts.log)

        hosts.notReady = null
        pairer.tryAgain()
        assertSame(Step.Calling, pairer.step.value)
    }

    @Test
    fun `a key that is not found calls nobody, and the same code goes on without a new one`() {
        val over = notFound()
        assertSame(Ending.KeyNotFound, over.ending)
        assertFalse(over.isAsking)
        pairer.tryAgain(withNewKey = true)
        assertSame("no yes without the question", over, pairer.step.value)
        assertEquals(listOf("ready"), hosts.log)

        hosts.notReady = null
        pairer.tryAgain()
        assertSame(Step.Calling, pairer.step.value)
        assertEquals(listOf("ready", "ready", "pair as Pixel 9"), hosts.log)
        hosts.codes.forEach { assertSame(code, it) }
    }

    @Test
    fun `Back on the question for a new key leads to the ending, and from there on`() {
        val over = notFound()
        over.isAsking = true
        pairer.back()
        assertSame(over, pairer.step.value)
        assertFalse(over.isAsking)
        pairer.back()
        assertNull(pairer.step.value)
        assertEquals(listOf("ready"), hosts.log)
    }

    @Test
    fun `the yes to a new key goes on with the same code`() {
        val over = notFound()
        hosts.notReady = null
        over.isAsking = true
        pairer.tryAgain(withNewKey = true)
        assertSame(Step.Calling, pairer.step.value)
        assertEquals(listOf("ready", LOSES, "pair as Pixel 9"), hosts.log)
        hosts.codes.forEach { assertSame(code, it) }

        pairer.back()
        assertSame("Stop leads to the ending", over, pairer.step.value)
        assertFalse("and not to the question", over.isAsking)
        pairer.tryAgain(withNewKey = true)
        assertSame(over, pairer.step.value)
        assertEquals(1, hosts.log.count { it == LOSES })
    }

    /** Whatever comes of it: each of these endings leaves the same code to be tried again. */
    @Test
    fun `the yes to a new key is for one press, and no later try has it`() {
        val after =
            mapOf(
                "the host was not reached" to {
                    hosts.notReady = null
                    hosts.hears = CompletableDeferred(PairFailed.NotReached(Unreached.NoAnswer))
                },
                "the yes was not kept" to {
                    hosts.notReady = null
                    hosts.keeps = false
                    hosts.hears = CompletableDeferred(Pair.Known)
                },
                "the key was not kept" to { hosts.notReady = Ready.KeyNotKept },
                "something broke" to { hosts.notReady = Ready.Bug(Broke("keys.rs:7")) },
                "it is not found all the same" to { hosts.notReady = Ready.KeyNotFound },
            )
        for ((what, comes) in after) {
            hosts.keeps = true
            notFound().isAsking = true
            comes()
            pairer.tryAgain(withNewKey = true)
            assertEquals(what, LOSES, hosts.log.last { it.startsWith("ready") })
            val over = pairer.step.value as Step.Over
            assertFalse(what, over.isAsking)

            pairer.tryAgain(withNewKey = true)
            assertSame(what, over, pairer.step.value)
            pairer.tryAgain()
            assertEquals(what, "ready", hosts.log.last { it.startsWith("ready") })
        }
    }

    @Test
    fun `a bug before the call is told with its place, and the same code goes on`() {
        hosts.notReady = Ready.Bug(Broke("keys.rs:7"))
        paste()
        assertEquals(Broke("keys.rs:7"), (ending() as Ending.NotPaired).why)
        assertTrue((pairer.step.value as Step.Over).canTryAgain)
    }

    @Test
    fun `a yes that cannot be kept is finished by trying again`() {
        hosts.keeps = false
        paste()
        hosts.asks().answer.complete(Paired.Yes)
        assertSame(Ending.YesNotKept, ending())
        assertEquals(0, hosts.log.count { it.startsWith("failed") })

        hosts.keeps = true
        hosts.hears = CompletableDeferred(Pair.Known)
        pairer.tryAgain()
        assertTrue(pairer.step.value is Step.Naming)
    }

    @Test
    fun `a name that cannot be kept says so, and stays to be tried again`() {
        paste()
        hosts.hears.complete(Pair.Known)
        val naming = pairer.step.value as Step.Naming
        hosts.keeps = false
        pairer.nameHost()
        assertSame(naming, pairer.step.value)
        assertTrue(naming.notKept)

        hosts.keeps = true
        pairer.nameHost()
        assertNull(pairer.step.value)
    }

    @Test
    fun `each text that is no code is told, and calls nobody`() {
        val told =
            mapOf(
                CodeRead.Newer to Ending.BadCode.Newer,
                CodeRead.ForBrowser to Ending.BadCode.ForBrowser,
                CodeRead.NotOne to Ending.BadCode.NotOne,
            )
        for ((read, ending) in told) {
            rust.reads = { read }
            paste()
            assertSame(ending, ending())
            assertFalse((pairer.step.value as Step.Over).canTryAgain)
        }
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `a bug in reading a code is told, and the same text is read again`() {
        rust.reads = { Broke("code.rs:3") }
        paste()
        assertEquals(Broke("code.rs:3"), (ending() as Ending.NotPaired).why)
        rust.reads = { CodeRead.Read(code) }
        pairer.tryAgain()
        assertSame(Step.Calling, pairer.step.value)
    }

    @Test
    fun `a clipboard without text is told`() {
        pairer.paste(Pasted.Empty)
        assertSame(Ending.NothingPasted.Empty, ending())
        pairer.paste(Pasted.NoText)
        assertSame(Ending.NothingPasted.NoText, ending())
    }

    @Test
    fun `each way that no code was scanned is told`() {
        val told =
            mapOf(
                Scanned.NoPlayServices to Ending.NoScan.NoPlayServices,
                Scanned.NoCamera to Ending.NoScan.NoCamera,
            )
        for ((scanned, ending) in told) {
            scan(scanned)
            assertSame(ending, ending())
        }
        scan(Scanned.Failed(205))
        assertEquals(205, (ending() as Ending.NoScan.Failed).number)
    }

    @Test
    fun `a scanner that is missing is waited for, and told once it did not come`() {
        scan(Scanned.NotThere)
        assertSame(Step.WaitingForScanner, pairer.step.value)
        assertFalse(pairer.opening.value)
        time.advanceTimeBy(4.minutes)
        assertSame(Ending.NoScan.DidNotCome, ending())
        assertTrue(scanner.fetches > 0)
    }

    @Test
    fun `a scan without a code leads back to where the user was, and says so until they go on`() {
        assertFalse(pairer.nothingScanned.value)
        scan(Scanned.GivenUp)
        assertNull(pairer.step.value)
        assertTrue(pairer.nothingScanned.value)

        pairer.start()
        assertFalse(pairer.nothingScanned.value)
        scan(Scanned.GivenUp)
        assertSame(Step.Start, pairer.step.value)
        pairer.back()
        assertFalse(pairer.nothingScanned.value)

        pairer.paste(Pasted.Empty)
        val over = pairer.step.value
        assertFalse(pairer.nothingScanned.value)
        scan(Scanned.GivenUp)
        assertSame(over, pairer.step.value)
        assertTrue(pairer.nothingScanned.value)
    }

    @Test
    fun `a second press opens no second camera`() {
        pairer.scan()
        pairer.scan()
        assertEquals(1, scanner.scans)
    }

    @Test
    fun `pasting ends the wait for the scanner`() {
        scan(Scanned.NotThere)
        paste()
        assertSame(Step.Calling, pairer.step.value)
        val scans = scanner.scans
        time.advanceTimeBy(5.minutes)
        assertEquals(scans, scanner.scans)
        assertSame(Step.Calling, pairer.step.value)
    }

    @Test
    fun `Back while the camera opens or is waited for leaves nothing running`() {
        pairer.scan()
        pairer.back()
        assertFalse(pairer.opening.value)
        scanner.says(Scanned.Text(SECRET))
        assertNull(pairer.step.value)
        assertEquals(emptyList<String>(), hosts.log)

        scan(Scanned.NotThere)
        pairer.back()
        assertNull(pairer.step.value)
        val scans = scanner.scans
        time.advanceTimeBy(5.minutes)
        assertEquals(scans, scanner.scans)
    }

    @Test
    fun `Back while the host is called ends the call and leads back`() {
        pairer.start()
        paste()
        pairer.back()
        assertSame(Step.Start, pairer.step.value)
        assertEquals(listOf("close", "failed: Stopped"), hosts.log.takeLast(2))
    }

    /** The host asks on, so the user has to hear what to answer there. */
    @Test
    fun `Back while the number shows ends the pairing and says so`() {
        paste()
        hosts.asks()
        pairer.back()
        val ending = ending() as Ending.NotPaired
        assertSame(PairFailed.Stopped, ending.why)
        assertTrue(ending.afterNumber)
        assertEquals(listOf("end", "close", "failed: Stopped"), hosts.log.takeLast(3))

        pairer.back()
        assertNull(pairer.step.value)
        assertEquals(1, hosts.log.count { it.startsWith("failed") })
    }

    @Test
    fun `a yes that came before Back counts`() {
        paste()
        val pairing = hosts.asks()
        pairing.answer.complete(Paired.Yes)
        pairer.back()
        assertNull(pairer.step.value)
        assertEquals(1, hosts.log.count { it == "paired" })
        assertEquals(0, hosts.log.count { it.startsWith("failed") })
    }

    @Test
    fun `Back after the yes keeps the choice`() {
        paste()
        hosts.hears.complete(Pair.Known)
        (pairer.step.value as Step.Naming).name = "Attic"
        pairer.back()
        assertNull(pairer.step.value)
        assertEquals("Attic", hosts.described?.name)
    }

    @Test
    fun `Back says once that the choice cannot be kept, and then leaves`() {
        paste()
        hosts.hears.complete(Pair.Known)
        val naming = pairer.step.value as Step.Naming
        hosts.keeps = false
        pairer.back()
        assertSame(naming, pairer.step.value)
        assertTrue(naming.notKept)
        pairer.back()
        assertNull(pairer.step.value)
        assertEquals("tried again", 2, hosts.log.count { it == "describe" })
    }

    @Test
    fun `an ending can be left while the phone is still being let go of`() {
        hosts.closed = CompletableDeferred()
        paste()
        hosts.asks().answer.complete(PairFailed.Refused)
        assertTrue(pairer.step.value is Step.Over)
        pairer.back()
        assertNull(pairer.step.value)
        hosts.closed.complete(Unit)
        assertEquals("failed: Refused", hosts.log.last())
        assertNull(pairer.step.value)
    }

    @Test
    fun `the next pairing calls nobody before the last one has let go of its phone`() {
        hosts.closed = CompletableDeferred()
        paste()
        pairer.back()
        paste()
        assertSame(Step.Calling, pairer.step.value)
        assertEquals(listOf("ready", "pair as Pixel 9", "close"), hosts.log)

        hosts.closed.complete(Unit)
        assertEquals(listOf("failed: Stopped", "ready", "pair as Pixel 9"), hosts.log.takeLast(3))
    }

    @Test
    fun `a bug in the app ends the attempt too`() {
        paste()
        hosts.hears.completeExceptionally(IllegalStateException("a test"))
        assertEquals("a test", broke.single().message)
        assertEquals(listOf("close", "failed: Stopped"), hosts.log.takeLast(2))
    }

    @Test
    fun `the phone is called what the user says, and by its model if that is nothing`() {
        pairer.namePhone("  My\nphone ")
        paste()
        assertTrue("pair as My phone" in hosts.log)

        pairer.back()
        pairer.namePhone(" \u200b ")
        paste()
        assertEquals("pair as Pixel 9", hosts.log.last())
    }

    @Test
    fun `what a host calls itself is shown as one line without what nobody sees`() {
        paste()
        hosts.asks(hostName = "Stu\u202edio\n\nMac")
        assertEquals("Studio Mac", (pairer.step.value as Step.Number).hostName)
    }

    @Test
    fun `no text of a step shows the number, a name or the code`() {
        val seen = mutableListOf<Step?>()
        pairer.start()
        seen += pairer.step.value
        paste()
        seen += pairer.step.value
        val pairing = hosts.asks(number = "4815", hostName = "Studio")
        seen += pairer.step.value
        pairing.answer.complete(Paired.Yes)
        seen += pairer.step.value
        hosts.notReady = Ready.KeyNotKept
        paste()
        seen += pairer.step.value

        assertEquals(5, seen.filterNotNull().size)
        for (step in seen + pairer + Pasted.Text(SECRET) + Scanned.Text(SECRET)) {
            assertNotNull(step)
            for (secret in listOf(SECRET, "4815", "Studio", "relay")) {
                assertFalse("$step", secret in "$step")
            }
        }
    }

    private fun paste() = pairer.paste(Pasted.Text(SECRET))

    /** Gets as far as the word that the key is not found. */
    private fun notFound(): Step.Over {
        hosts.notReady = Ready.KeyNotFound
        paste()
        return pairer.step.value as Step.Over
    }

    private fun scan(comes: Scanned) {
        scanner.comes = CompletableDeferred()
        pairer.scan()
        scanner.says(comes)
    }

    private fun ending(): Ending = (pairer.step.value as Step.Over).ending

    private companion object {
        const val SECRET = "a made-up code"

        /** What [ScriptedHosts] note of a try that has the yes. */
        const val LOSES = "ready, the others may be lost"

        /** After these only a new code pairs. */
        val final =
            setOf(
                PairFailed.Used,
                PairFailed.Expired,
                PairFailed.Unanswered,
                PairFailed.Refused,
                PairFailed.Ended,
            )

        val failures =
            final +
                PairFailed.NotKnown +
                PairFailed.VersionsDoNotFit(Side.App, "9.9.9") +
                PairFailed.VersionsDoNotFit(Side.Host, "0.0.1") +
                Unreached.entries.map(PairFailed::NotReached) +
                PairFailed.TryAgain +
                PairFailed.Stopped +
                Broke("pair.rs:12")
    }
}
