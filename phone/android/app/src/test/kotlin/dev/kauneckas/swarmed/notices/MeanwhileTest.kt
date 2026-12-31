package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushTried
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the user does, and what another host does, while something waits for Google or for the host. */
@OptIn(ExperimentalCoroutinesApi::class)
class MeanwhileTest {
    private val on = NoticesStand.On(emptySet())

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
