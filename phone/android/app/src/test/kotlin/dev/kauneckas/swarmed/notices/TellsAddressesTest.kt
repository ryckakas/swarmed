package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.time.Duration.Companion.seconds

/** Which hosts are told of another address while the app is closed, and what each answer makes of it. */
@OptIn(ExperimentalCoroutinesApi::class)
class TellsAddressesTest {
    private val instance = Instance("an instance", A_KEY)
    private val address = PushAddress("an address", "a key", "a secret")
    private val off = setOf(WaitingKind.Failed)

    @Test
    fun `a host is owed an address that it never had, and nothing else is owed`() {
        val place = Place(instance, address)
        assertSame(place, KeptNotices(isOn = true, place = place).owed())

        val refused = Refused(emptySet(), "an older version")
        val none =
            mapOf(
                "off" to KeptNotices(isOn = false, place = place),
                "forgotten" to KeptNotices(isOn = true, place = place, isGone = true),
                "never set up" to KeptNotices(isOn = true),
                "without an address" to on(Place(instance)),
                "spent" to on(place.spent()),
                "refused" to on(Place(instance, address, refused = refused)),
                "perhaps told" to on(place.beingTold()),
                "told" to on(place.taken(emptySet())),
            )
        for ((why, kept) in none) assertNull(why, kept.owed())
    }

    private fun on(place: Place) = KeptNotices(isOn = true, place = place)

    @Test
    fun `the host is told the address, its own key and the kinds that are off, and that is kept`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            val go = hosts.Go(off = AndroidLets(showAny = true, off = off))
            assertEquals(false, go.isWorthAnother)
            with(hosts.world) {
                val told = checkNotNull(host.registered)
                assertEquals(place.address?.address, told.address)
                assertEquals(A_KEY, told.signer)
                assertEquals(off, told.off)
                assertTrue(place.isTold(off))
                assertSetUp()
            }
            hosts.Go()
            assertEquals("and not once more", 1, hosts.world.timesTold)
        }

    @Test
    fun `that it may have the address is on the disk before it is told`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            var before: HostHas? = null
            hosts.world.host.registers = {
                before = hosts.world.place.hostHas
                null
            }
            hosts.Go()
            assertEquals(HostHas.Perhaps, before)
        }

    /** What the host has after each answer, as far as the phone knows, and whether another go may help. */
    @Test
    fun `only a host that was certainly not told, and may be later, is told again`() =
        runTest {
            val no = HostHas.No
            val perhaps = HostHas.Perhaps
            val expected =
                listOf<Triple<PushDone, HostHas, Boolean>>(
                    Triple(PushDone.Done, HostHas.Yes, false),
                    Triple(asked(AskFailed.NotSent), no, true),
                    Triple(refused(503), no, true),
                    Triple(refused(400), no, false),
                    Triple(refused(409), no, false),
                    Triple(refused(500), no, false),
                    Triple(PushFailed.TooOld, no, false),
                    Triple(asked(AskFailed.NotPaired), no, false),
                    Triple(asked(AskFailed.NotDone), no, false),
                    Triple(asked(AskFailed.NoAnswer), perhaps, false),
                    Triple(asked(AskFailed.AnswerGone), perhaps, false),
                    Triple(asked(AskFailed.TooLarge), perhaps, false),
                    Triple(asked(AskFailed.NotUnderstood), perhaps, false),
                    Triple(asked(Broke("IllegalStateException")), perhaps, false),
                )
            for ((answer, has, isWorthAnother) in expected) {
                val hosts = OwedHosts(this).allChange()
                // One that says so has taken it.
                hosts.world.host.registers = { answer.takeUnless { it is PushDone.Done } }
                val go = hosts.Go()
                assertEquals("$answer", 1, hosts.world.timesTold)
                assertEquals("$answer", has, hosts.world.place.hostHas)
                assertEquals("$answer", isWorthAnother, go.isWorthAnother)
                assertTrue("$answer turns nothing off", hosts.world.kept.isOn)

                hosts.world.host.registers = { null }
                hosts.world.starts().linked()
                val isRefused = answer is PushFailed && answer.status() == NEVER_TAKEN
                if (!isRefused) hosts.world.assertSetUp("$answer, and then a link")
            }
        }

    private fun asked(why: AskFailed) = PushFailed.Asked(why)

    @Test
    fun `an address that the host never takes is not told again by this version`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            hosts.world.host.registers = { refused(400) }
            hosts.Go()
            assertEquals(
                "1",
                hosts.world.place.refused
                    ?.version,
            )
            hosts.Go()
            hosts.world.starts().linked()
            assertEquals(1, hosts.world.timesTold)
        }

    @Test
    fun `an answer does not count for another address that came meanwhile, which is told next`() =
        runTest {
            for (answer in listOf(PushDone.Done, asked(AskFailed.NotSent), refused(400))) {
                val hosts = OwedHosts(this).allChange()
                val world = hosts.world
                val waits = CompletableDeferred<PushDone?>()
                world.host.registers = { waits.await() }
                val go = hosts.Go()
                val now = world.changes()
                waits.complete(answer)
                runCurrent()
                assertTrue("$answer", go.isWorthAnother != null)
                assertSame("$answer", now, world.place.address)
                assertEquals("$answer", HostHas.No, world.place.hostHas)
                assertNull("$answer", world.place.refused)

                world.host.registers = { null }
                hosts.Go()
                assertEquals("$answer", now.address, world.host.registered?.address)
                world.assertSetUp("$answer")
            }
        }

    @Test
    fun `an answer changes nothing once they are off, or the host is forgotten or paired anew`() =
        runTest {
            val meanwhile =
                mapOf<String, (KeptNotices) -> KeptNotices>(
                    "turned off" to { it.turned(false) },
                    "turned off and on" to { it.turned(false).turned(true) },
                    "forgotten" to { it.forgotten() },
                    "paired anew" to { it.pairedAnew() },
                )
            for ((what, does) in meanwhile) {
                val hosts = OwedHosts(this).allChange()
                val world = hosts.world
                val waits = CompletableDeferred<Unit>()
                world.host.registers = { waits.await().let { null } }
                val go = hosts.Go()
                val after = does(world.kept)
                world.disk.now.value = after
                waits.complete(Unit)
                runCurrent()
                assertEquals(what, false, go.isWorthAnother)
                assertSame(what, after, world.kept)
                hosts.Go()
                assertEquals(what, 1, world.timesTold)
            }
        }

    @Test
    fun `what the disk does not take first is not told, and is the next time`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            hosts.world.disk.isFull = true
            assertEquals(true, hosts.Go().isWorthAnother)
            assertEquals(0, hosts.world.timesTold)
            hosts.world.disk.isFull = false
            assertEquals(false, hosts.Go().isWorthAnother)
            hosts.world.assertSetUp()
        }

    @Test
    fun `what the disk does not take afterwards stays uncertain, until the next link`() =
        runTest {
            for (answer in listOf(PushDone.Done, asked(AskFailed.NotSent))) {
                val hosts = OwedHosts(this).allChange()
                val world = hosts.world
                world.host.registers = {
                    world.disk.isFull = true
                    answer
                }
                assertEquals("$answer", false, hosts.Go().isWorthAnother)
                assertEquals("$answer", HostHas.Perhaps, world.place.hostHas)
                world.disk.isFull = false
                world.host.registers = { null }
                world.starts().linked()
                world.assertSetUp("$answer")
            }
        }

    @Test
    fun `a host that does not answer holds no other up, and one owed nothing is not called`() =
        runTest {
            val hosts = OwedHosts(this, "Studio", "Mac", "Loft")
            hosts["Loft"].setUp()
            hosts["Studio"].changes()
            hosts["Mac"].changes()
            val waits = CompletableDeferred<PushDone>()
            hosts["Studio"].host.registers = { waits.await() }
            val go = hosts.Go()
            hosts["Mac"].assertOneIsTold()
            assertNull("it waits for the other", go.isWorthAnother)
            waits.complete(asked(AskFailed.NotSent))
            runCurrent()
            assertEquals("one is worth it", true, go.isWorthAnother)
            assertEquals(0, hosts["Loft"].timesTold)

            hosts["Studio"].host.registers = { null }
            hosts.Go()
            hosts["Studio"].assertOneIsTold()
            assertEquals("the other knows it", 1, hosts["Mac"].timesTold)
        }

    /** All of [World.assertSetUp] but that Google has no address of another host's. */
    private fun World.assertOneIsTold() {
        assertEquals(place.address?.address, host.registered?.address)
        assertEquals(HostHas.Yes, place.hostHas)
    }

    @Test
    fun `stopped, a call that says at once what came of it counts as ever`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            val says = CompletableDeferred<PushDone>()
            hosts.world.host.registers = { says.await() }
            val go = hosts.Go()
            go.stop.complete()
            says.complete(asked(AskFailed.NotSent))
            runCurrent()
            assertEquals(true, go.isWorthAnother)
            assertEquals(HostHas.No, hosts.world.place.hostHas)
        }

    @Test
    fun `stopped, a call that says nothing for a moment leaves it uncertain`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            hosts.world.host.registers = { awaitCancellation() }
            val go = hosts.Go()
            advanceTimeBy(60.seconds)
            assertNull("nobody but the call and the job have a limit", go.isWorthAnother)
            go.stop.complete()
            advanceTimeBy(1.seconds)
            assertNull(go.isWorthAnother)
            runCurrent()
            assertEquals(false, go.isWorthAnother)
            assertEquals(HostHas.Perhaps, hosts.world.place.hostHas)
        }

    /**
     * The user opens the app while the host is told: the call gives up, but the link that comes up instead
     * may be faster than what the call has to say.
     */
    @Test
    fun `a link that told the host meanwhile is not contradicted by a call that did not`() =
        runTest {
            val hosts = OwedHosts(this).allChange()
            val world = hosts.world
            val waits = CompletableDeferred<PushDone>()
            world.host.registers = { waits.await() }
            hosts.Go()
            world.host.registers = { null }
            world.starts().linked()
            world.assertSetUp()
            waits.complete(asked(AskFailed.NotSent))
            runCurrent()
            assertEquals(HostHas.Yes, world.place.hostHas)
        }

    /** Killed there, the app comes to the same in the end, by another go, by a link or by both. */
    @Test
    fun `killed at any moment, no address is lost and none that is dead is told`() =
        runTest {
            var steps = 0
            do {
                val hosts = OwedHosts(this).allChange()
                val world = hosts.world
                val name = world.place.instance.name
                val one = hosts.Go(steps++)
                val isCertain = world.place.hostHas != HostHas.Perhaps
                hosts.Go()
                if (isCertain) world.assertSetUp("killed after $steps, and another go")
                val isOfOneLife = world.host.registered != null
                world.starts().linked()
                world.assertSetUp("killed after $steps, and a link")
                assertTrue(isOfOneLife)
                assertEquals("the instance is the same", name, world.place.instance.name)
            } while (one.life.wasKilled)
            assertTrue("$steps", steps > STEPS_OF_ONE)
        }

    /** The address that the host may have dies before the app is opened. The host says so over the link. */
    @Test
    fun `killed at any moment, an address that is dead by the next link is replaced`() =
        runTest {
            var steps = 0
            do {
                val hosts = OwedHosts(this).allChange()
                val world = hosts.world
                val told = world.place.address?.address
                val one = hosts.Go(steps++)
                val isThere = world.host.registered?.address == told
                if (isThere) world.host.findsItDead()
                world.starts().linked()
                world.assertSetUp("killed after $steps")
                if (isThere) assertFalse(world.host.registered?.address == told)
            } while (one.life.wasKilled)
            assertTrue("$steps", steps > STEPS_OF_ONE)
        }

    private companion object {
        /** Two around each of two writes and one call. */
        const val STEPS_OF_ONE = 6
    }
}
