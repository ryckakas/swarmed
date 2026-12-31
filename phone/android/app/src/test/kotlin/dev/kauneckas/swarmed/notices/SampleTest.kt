package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.everyAskFailed
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushTried
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/** What comes of a sample, by each thing that the host may say to it. */
class SampleTest {
    @Test
    fun `what the host says of it is told, and nothing else is done`() =
        runTest {
            val all =
                mapOf(
                    PushTried.Sent to SampleCame.Taken,
                    PushTried.NotReached to SampleCame.GoogleNotReached,
                    PushTried.Unknown to SampleCame.NobodyKnows,
                    refused(429) to SampleCame.TooSoon,
                    refused(500) to SampleCame.HostAtFault,
                    refused(503) to SampleCame.HostAtFault,
                    refused(400) to SampleCame.NobodyKnows,
                    refused(404) to SampleCame.NobodyKnows,
                    PushFailed.Asked(AskFailed.NotSent) to SampleCame.NotAsked,
                    PushFailed.Asked(AskFailed.NoAnswer) to SampleCame.NobodyKnows,
                )
            for ((said, came) in all) {
                val world = World(this)
                val app = world.setUp()
                val asked = world.host.timesAsked
                world.host.tried = { said }
                assertEquals("$said", came, app.tries())
                assertEquals("$said", asked, world.host.timesAsked)
                world.assertSetUp("$said")
            }
        }

    @Test
    fun `an address that is gone is given up, and the phone is set up anew before that is said`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.tried = {
                world.host.findsItDead()
                PushTried.Gone
            }
            assertEquals(SampleCame.SetUpAnew, app.tries())
            world.assertSetUp()
            assertEquals(listOf("address 1", "address 2"), world.host.told.map { it.address })
        }

    /** As a host may that has not noted yet what Google said. */
    @Test
    fun `it is given up also where the host still takes it for one that works`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.tried = { PushTried.Gone }
            assertEquals(SampleCame.SetUpAnew, app.tries())
            world.assertSetUp()
            assertEquals(setOf("address 1"), world.google.dead)
        }

    @Test
    fun `where it cannot be set up anew the switch says why`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.tried = {
                world.host.findsItDead()
                PushTried.Gone
            }
            world.google.says = { AddressGot.NotReached }
            assertEquals(SampleCame.SeeSwitch, app.tries())
            assertEquals(NoticesStand.GoogleNotReached, app.stand)
        }

    @Test
    fun `after a 409 the host is asked how notices stand by now`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.tried = {
                world.host.isOn = false
                refused(STANDS_OTHERWISE)
            }
            assertEquals(SampleCame.SeeSwitch, app.tries())
            assertEquals(NoticesStand.OffOnHost, app.stand)

            world.host.isOn = true
            app.linked()
            world.host.tried = {
                world.host.key = ANOTHER_KEY
                refused(STANDS_OTHERWISE)
            }
            assertEquals(SampleCame.SetUpAnew, app.tries())
            world.assertSetUp()
        }

    @Test
    fun `a host that has become too old is said by the switch`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.tried = { PushFailed.TooOld }
            world.host.standing = { PushFailed.TooOld }
            assertEquals(SampleCame.SeeSwitch, app.tries())
            assertEquals(NoticesStand.HostTooOld, app.stand)
        }

    @Test
    fun `without a link nobody is asked`() =
        runTest {
            val world = World(this)
            world.host.tried = { error("the host was asked") }
            assertEquals(SampleCame.NotAsked, world.starts().linked().tries())
            assertEquals(SampleCame.NotAsked, world.setUp().does { linked(null) }.tries())
        }

    @Test
    fun `there is a word for whatever keeps an answer from coming`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            val said =
                everyAskFailed.map { why ->
                    world.host.tried = { PushFailed.Asked(why) }
                    checkNotNull(app.tries())
                }
            assertEquals(
                setOf(SampleCame.NotAsked, SampleCame.NobodyKnows),
                said.toSet(),
            )
        }
}
