package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the user does, and what another host does, while something waits for Google or for the host. */
@OptIn(ExperimentalCoroutinesApi::class)
class MeanwhileTest {
    private val on = NoticesStand.On(emptySet())
    private val off = setOf(WaitingKind.Failed)

    @Test
    fun `an address that comes after they were turned off is neither kept nor told`() =
        runTest {
            val world = World(this)
            val google = CompletableDeferred<Unit>()
            world.google.says = {
                google.await()
                null
            }
            val app = world.starts().linked().turns(true)
            assertEquals(NoticesStand.BeingSetUp, app.stand)
            assertEquals(NoticesStand.Off, app.turns(false).stand)
            google.complete(Unit)
            runCurrent()
            assertNull(world.kept.place)
            assertEquals(0, world.host.told.size)
            world.assertNothingLeft()
        }

    @Test
    fun `turned off and on again while Google is waited for, only the second one counts`() =
        runTest {
            val world = World(this)
            val google = CompletableDeferred<Unit>()
            world.google.says = {
                google.await()
                null
            }
            val app = world.starts().linked().turns(true)
            app.turns(false).turns(true)
            google.complete(Unit)
            assertEquals(on, app.stand)
            world.assertSetUp()
            assertEquals(1, world.host.told.size)
        }

    /** The host may have done by then what it was asked, and says so over the next link. */
    @Test
    fun `turned off while the host is told, nothing is left after the next link`() =
        runTest {
            val world = World(this)
            world.host.registers = {
                world.host.takes(world.host.told.last())
                CompletableDeferred<Nothing>().await()
            }
            val app = world.starts().linked().turns(true)
            assertEquals(HostHas.Perhaps, world.kept.place?.hostHas)
            app.turns(false)
            assertNull(world.kept.place)
            app.linked()
            world.assertNothingLeft()
        }

    @Test
    fun `nothing is kept or told of a host that is forgotten while something waits`() =
        runTest {
            val waits = CompletableDeferred<Unit>()
            val each =
                listOf<World.(suspend () -> Nothing?) -> Unit>(
                    { google.says = it },
                    { host.standing = it },
                    { host.registers = it },
                )
            for (waiting in each) {
                val world = World(this).apply { waiting { waits.await().let { null } } }
                val app = world.starts().linked().turns(true)
                val told = world.host.told.size
                world.disk.now.value = world.kept.forgotten()
                waits.complete(Unit)
                app.does { linked(null) }.does { tidies() }
                world.host.registered = null
                assertEquals(told, world.host.told.size)
                world.assertNothingLeft()
                assertEquals(NoticesStand.Off, app.stand)
            }
        }

    @Test
    fun `a forgotten host is not turned on, and paired anew it begins with them off`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.disk.now.value = world.kept.forgotten()
            var isKept = true
            app.does { isKept = turns(true) }
            assertFalse(isKept)
            assertEquals(NoticesStand.Off, app.stand)

            world.disk.now.value = world.kept.pairedAnew()
            world.host.registered = null
            assertEquals(NoticesStand.Off, app.linked().stand)
            world.assertNothingLeft()
            assertEquals(on, app.turns(true).stand)
            world.assertSetUp()
        }

    @Test
    fun `a sample that finds the address gone turns nothing on that was turned off meanwhile`() =
        runTest {
            val world = World(this)
            val google = CompletableDeferred<Unit>()
            world.host.tried = {
                google.await()
                PushTried.Gone
            }
            val app = world.setUp()
            var came: SampleCame? = null
            app.does { came = tries() }.turns(false)
            google.complete(Unit)
            runCurrent()
            assertEquals(SampleCame.SeeSwitch, came)
            world.assertNothingLeft()
        }

    /** What came of the call is about the one before, which the host may have now. */
    @Test
    fun `an address that changes while the host is told the one before is told next`() =
        runTest {
            val each =
                listOf(
                    null,
                    refused(NEVER_TAKEN),
                    refused(STANDS_OTHERWISE),
                    refused(500),
                    PushFailed.Asked(AskFailed.NoAnswer),
                )
            for (answer in each) {
                val why = "$answer"
                val world = World(this)
                val app = world.setUp()
                val waits = CompletableDeferred<PushDone?>()
                world.host.registers = { waits.await() }
                app.does { lets(AndroidLets(showAny = true, off = off)) }
                assertEquals(why, 2, world.host.told.size)
                val now = world.google.changes("instance 1")
                app.hears { notesAddress("instance 1", now) }
                world.host.registers = { null }
                waits.complete(answer)
                runCurrent()
                assertSame(why, now, world.kept.place?.address)

                assertEquals(why, NoticesStand.On(off), app.linked().stand)
                world.assertSetUp(why)
                assertEquals(why, now.address, world.host.registered?.address)
                assertEquals(why, 1, world.google.asked)
            }
        }

    @Test
    fun `after the host's yes or no to the one before, the new one is told over the same link`() =
        runTest {
            for (answer in listOf(null, refused(NEVER_TAKEN))) {
                val world = World(this)
                val waits = CompletableDeferred<PushDone?>()
                world.host.registers = { waits.await() }
                val app = world.starts().linked().turns(true)
                val now = world.google.changes("instance 1")
                app.hears { notesAddress("instance 1", now) }
                world.host.registers = { null }
                waits.complete(answer)
                assertEquals(on, app.stand)
                world.assertSetUp("$answer")
                assertEquals(listOf("address 1", now.address), world.host.told.map { it.address })
            }
        }

    @Test
    fun `a sample that finds the address gone says nothing of one that came meanwhile`() =
        runTest {
            val world = World(this)
            val waits = CompletableDeferred<PushTried>()
            world.host.tried = { waits.await() }
            val app = world.setUp()
            var came: SampleCame? = null
            app.does { came = tries() }
            val now = world.google.changes("instance 1")
            app.hears { notesAddress("instance 1", now) }
            world.host.findsItDead()
            waits.complete(PushTried.Gone)
            runCurrent()
            assertEquals(SampleCame.SetUpAnew, came)
            world.assertSetUp()
            assertEquals(1, world.google.asked)
        }

    @Test
    fun `two hosts at the same time have nothing to do with each other`() =
        runTest {
            val google = MadeUpGoogle()
            val studio = World(this, google, "studio")
            val mac = World(this, google, "mac")
            mac.host.key = ANOTHER_KEY
            val waits = CompletableDeferred<Unit>()
            google.says = {
                waits.await()
                null
            }
            val apps = listOf(studio, mac).map { it.starts().linked().turns(true) }
            waits.complete(Unit)
            assertEquals(listOf(on, on), apps.map { it.stand })
            assertEquals(setOf("studio 1", "mac 1"), google.works.keys)
            val told = listOf(studio, mac).map { it.host.told.single() }
            assertEquals(listOf(A_KEY, ANOTHER_KEY), told.map { google.signers[it.address] })

            val before = mac.kept
            apps.first().turns(false)
            apps.first().hears { notesSpent("mac 1") }.hears { notesAddress("mac 1", null) }
            assertEquals("the other one is as it was", on, apps.last().stand)
            assertTrue(before === mac.kept)
            mac.assertSetUp()
            studio.host.also { assertNull(it.registered) }
        }

    @Test
    fun `a link that is lost while Google is waited for does not lose the address`() =
        runTest {
            val world = World(this)
            val google = CompletableDeferred<Unit>()
            world.google.says = {
                google.await()
                null
            }
            val app = world.starts().linked().turns(true)
            world.host.registers = { PushFailed.TooOld }
            app.does { linked(null) }
            google.complete(Unit)
            runCurrent()
            assertEquals(
                "address 1",
                world.kept.place
                    ?.address
                    ?.address,
            )
            world.host.registers = { null }
            assertEquals(on, app.linked().stand)
            assertEquals(1, world.google.asked)
        }
}
