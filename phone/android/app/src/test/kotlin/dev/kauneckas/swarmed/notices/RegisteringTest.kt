package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.everyAskFailed
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** How one host comes to send this phone notices, by each thing that it and Google may say. */
class RegisteringTest {
    private val on = NoticesStand.On(emptySet())
    private val noFinished = setOf(WaitingKind.Finished)

    @Test
    fun `once they are on and there is a link the host is told an address for its key`() =
        runTest {
            val world = World(this)
            val app = world.starts().linked()
            assertEquals(NoticesStand.Off, app.stand)
            assertEquals("nothing is asked of Google while they are off", 0, world.google.asked)

            app.turns(true)
            world.assertSetUp()
            assertEquals(on, app.stand)
            val told = world.host.told.single()
            assertEquals(listOf(A_KEY, "address 1"), listOf(told.signer, told.address))
            assertEquals(listOf("key 1", "secret 1"), listOf(told.key, told.secret))
        }

    @Test
    fun `turned on without a link they are set up over the next one`() =
        runTest {
            val world = World(this)
            val app = world.starts().turns(true)
            assertEquals(NoticesStand.NotConnected, app.stand)
            assertEquals(0, world.google.asked)
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
        }

    @Test
    fun `a link that comes again changes nothing once the host knows all`() =
        runTest {
            val world = World(this)
            world.setUp().linked()
            world.starts().linked()
            world.assertSetUp()
            assertEquals(1, world.host.told.size)
            assertEquals(1, world.google.asked)
            assertEquals(4, world.host.timesAsked)
        }

    @Test
    fun `a link that finds all as it was has nothing written`() =
        runTest {
            val each =
                listOf<World.() -> Unit>(
                    {},
                    { host.isOn = false },
                    { host.standing = { PushFailed.TooOld } },
                    { host.registers = { refused(NEVER_TAKEN) } },
                    { google.says = { AddressGot.NoPlayServices } },
                )
            for ((number, stands) in each.withIndex()) {
                val world = World(this).apply(stands)
                val app = world.setUp()
                val before = world.disk.writes
                app.linked()
                world.starts().linked()
                assertEquals("$number", before, world.disk.writes)
            }
            val off = World(this)
            off.starts().linked()
            assertEquals("while they are off", 0, off.disk.writes)
        }

    @Test
    fun `a host that is too old is told apart, and set up once it is not any more`() =
        runTest {
            val world = World(this)
            world.host.standing = { PushFailed.TooOld }
            val app = world.starts().linked().turns(true)
            assertEquals(NoticesStand.HostTooOld, app.stand)
            assertEquals(0, world.google.asked)
            world.host.standing = { null }
            assertEquals(on, app.linked().stand)
        }

    @Test
    fun `while they are off on the host nothing is registered, and the phone remembers it`() =
        runTest {
            val world = World(this)
            world.host.isOn = false
            assertEquals(
                NoticesStand.OffOnHost,
                world
                    .starts()
                    .linked()
                    .turns(true)
                    .stand,
            )
            assertEquals(0, world.google.asked)
            val later = world.starts()
            assertEquals("also without a link", NoticesStand.OffOnHost, later.stand)
            world.host.isOn = true
            assertEquals(on, later.linked().stand)
            world.assertSetUp()
        }

    @Test
    fun `an address stays while they are off on the host for a time`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.isOn = false
            assertEquals(NoticesStand.OffOnHost, app.linked().stand)
            world.host.isOn = true
            assertEquals(on, app.linked().stand)
            assertEquals(1, world.google.asked)
            world.assertSetUp()
        }

    @Test
    fun `for another key of the host's there is another instance and another address`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.key = ANOTHER_KEY
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
            assertEquals(setOf("instance 2"), world.google.works.keys)
            assertEquals(setOf("address 1"), world.google.dead)
            assertEquals(
                ANOTHER_KEY,
                world.host.told
                    .last()
                    .signer,
            )
        }

    /** [MadeUpHost] fails the test if it is told a dead one. */
    @Test
    fun `an address that the host had and has no more is never told again`() =
        runTest {
            for (startsAnew in listOf(false, true)) {
                val world = World(this)
                val before = world.setUp()
                world.host.findsItDead()
                val app = if (startsAnew) world.starts() else before
                assertEquals(on, app.linked().stand)
                world.assertSetUp()
                assertEquals(listOf("address 1", "address 2"), world.host.told.map { it.address })
            }
        }

    @Test
    fun `an address that was not sent to the host is told over the next link`() =
        runTest {
            val world = World(this)
            world.host.registers = { PushFailed.Asked(AskFailed.NotSent) }
            val app = world.starts().linked().turns(true)
            assertEquals(NoticesStand.NotConnected, app.stand)
            assertEquals(HostHas.No, world.kept.place?.hostHas)
            world.host.registers = { null }
            assertEquals(on, world.starts().linked().stand)
            world.assertSetUp()
            assertEquals("the same one", 1, world.google.asked)
        }

    /** What it says next tells the two apart, and nothing else can. */
    @Test
    fun `an address that the host may have had is told again, or given up if it has none`() =
        runTest {
            for (tookIt in listOf(true, false)) {
                val world = World(this)
                world.host.registers = {
                    if (tookIt) world.host.takes(world.host.told.last())
                    PushFailed.Asked(AskFailed.NoAnswer)
                }
                val app = world.starts().linked().turns(true)
                assertEquals(HostHas.Perhaps, world.kept.place?.hostHas)
                assertEquals(NoticesStand.NotConnected, app.stand)
                world.host.registers = { null }
                assertEquals(on, app.linked().stand)
                world.assertSetUp()
                assertEquals("$tookIt", if (tookIt) 1 else 2, world.google.asked)
            }
        }

    @Test
    fun `kinds that are off are told, and told again once they are others`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            app.does { lets(AndroidLets(showAny = true, off = noFinished)) }
            assertEquals(NoticesStand.On(noFinished), app.stand)
            assertEquals(listOf(emptySet(), noFinished), world.host.told.map { it.off })

            app.does { linked(null) }.does { lets(ALL_KINDS_ON) }
            assertEquals("not over a link that is gone", 2, world.host.told.size)
            assertEquals("Android itself shows none of a kind that is off", on, app.stand)
            app.linked()
            assertEquals(listOf(emptySet(), noFinished, emptySet()), world.host.told.map { it.off })
            assertEquals("all by one address", 1, world.google.asked)
            world.assertSetUp()
        }

    @Test
    fun `kinds that the host may not have heard of are told again, also if they are as before`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            world.host.registers = { PushFailed.Asked(AskFailed.NoAnswer) }
            app.does { lets(AndroidLets(showAny = true, off = noFinished)) }
            assertNull(world.kept.place?.toldOff)
            world.host.registers = { null }
            app.does { linked(null) }.does { lets(ALL_KINDS_ON) }.linked()
            assertEquals(listOf(emptySet(), noFinished, emptySet()), world.host.told.map { it.off })
            world.assertSetUp()
        }

    @Test
    fun `after a 409 the host is asked again, and the phone goes by what it says then`() =
        runTest {
            val world = World(this)
            world.host.registers = {
                world.host.registers = { null }
                world.host.key = ANOTHER_KEY
                refused(STANDS_OTHERWISE)
            }
            assertEquals(on, world.setUp().stand)
            world.assertSetUp()
            assertEquals(listOf(A_KEY, ANOTHER_KEY), world.host.told.map { it.signer })

            val other = World(this)
            other.host.registers = {
                other.host.isOn = false
                refused(STANDS_OTHERWISE)
            }
            assertEquals(NoticesStand.OffOnHost, other.setUp().stand)
            assertEquals(1, other.host.told.size)
        }

    @Test
    fun `a host that says 409 again and again is asked twice more over one link`() =
        runTest {
            val world = World(this)
            world.host.registers = { refused(STANDS_OTHERWISE) }
            val app = world.starts().turns(true).linked()
            assertEquals(3, world.host.timesAsked)
            assertEquals(3, world.host.told.size)
            assertEquals("each time by the same address", 1, world.google.asked)
            assertEquals("no list on the host says why", NoticesStand.NotConnected, app.stand)
            app.turns(true)
            assertEquals("no more over this link", 4, world.host.told.size)
            world.host.registers = { null }
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
        }

    @Test
    fun `what the host never takes is not told again, but for other kinds or by a newer app`() =
        runTest {
            val world = World(this)
            world.host.registers = { refused(NEVER_TAKEN) }
            val app = world.starts().linked().turns(true)
            assertEquals(NoticesStand.AppNotUnderstood, app.stand)
            assertEquals(NoticesStand.AppNotUnderstood, app.linked().stand)
            val later = world.starts()
            assertEquals("also without a link", NoticesStand.AppNotUnderstood, later.stand)
            assertEquals(NoticesStand.AppNotUnderstood, later.linked().stand)
            assertEquals(1, world.host.told.size)

            later.does { lets(AndroidLets(showAny = true, off = noFinished)) }
            assertEquals(2, world.host.told.size)

            world.host.registers = { null }
            assertEquals(on, world.starts(version = "2").linked().stand)
            world.assertSetUp()
            assertEquals("the older app may have got it wrongly", 2, world.google.asked)
        }

    /** Of the others that user would look for the reason where there is none. */
    @Test
    fun `only a fault of the host's own sends the user to what it lists`() =
        runTest {
            val all =
                mapOf(
                    401 to NoticesStand.NotConnected,
                    404 to NoticesStand.NotConnected,
                    413 to NoticesStand.NotConnected,
                    500 to NoticesStand.HostAtFault,
                    503 to NoticesStand.HostAtFault,
                )
            for ((status, stand) in all) {
                val asked = World(this)
                asked.host.standing = { refused(status) }
                assertEquals("$status", stand, asked.setUp().stand)
                val told = World(this)
                told.host.registers = { refused(status) }
                assertEquals("$status", stand, told.setUp().stand)
            }
        }

    @Test
    fun `a fault on the host is said, and tried again over the next link alone`() =
        runTest {
            val world = World(this)
            world.host.standing = { refused(500) }
            val app = world.starts().linked().turns(true)
            assertEquals(NoticesStand.HostAtFault, app.stand)

            world.host.standing = { null }
            world.host.registers = { refused(500) }
            assertEquals(NoticesStand.HostAtFault, app.linked().stand)
            assertEquals(1, world.host.told.size)

            world.host.registers = { null }
            assertEquals(on, app.linked().stand)
            assertEquals("it refused, so it never had the address", 1, world.google.asked)
            world.assertSetUp()
        }

    @Test
    fun `without Google there is no address, and it is asked again over the next link`() =
        runTest {
            val all =
                mapOf(
                    AddressGot.NoPlayServices to NoticesStand.NoPlayServices,
                    AddressGot.NotReached to NoticesStand.GoogleNotReached,
                )
            for ((said, stand) in all) {
                val world = World(this)
                world.google.says = { said }
                val app = world.starts().linked().turns(true)
                assertEquals(stand, app.stand)
                assertEquals(emptyList<Any>(), world.host.told)
                world.google.says = { null }
                assertEquals(on, app.linked().stand)
                world.assertSetUp()
                assertEquals("the same instance", setOf("instance 1"), world.google.works.keys)
            }
        }

    @Test
    fun `whatever keeps an answer from coming, the next link mends it`() =
        runTest {
            for (why in everyAskFailed) {
                val failed = PushFailed.Asked(why)
                val world = World(this)
                world.host.standing = { failed }
                val app = world.starts().linked().turns(true)
                assertFalse("$why", app.stand is NoticesStand.On)
                assertEquals("$why", 0, world.google.asked)

                world.host.standing = { null }
                world.host.registers = { failed }
                assertFalse("$why", app.linked().stand is NoticesStand.On)
                assertEquals("$why", 1, world.host.told.size)

                world.host.registers = { null }
                assertEquals("$why", on, app.linked().stand)
                world.assertSetUp("$why")
            }
        }

    @Test
    fun `turned off, the address is given up and the host is told`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            assertEquals(NoticesStand.Off, app.turns(false).stand)
            world.assertNothingLeft()
            assertEquals(1, world.host.timesEnded)
            app.linked()
            assertEquals("once is enough", 1, world.host.timesEnded)

            assertEquals("as new after that", on, app.turns(true).stand)
            world.assertSetUp()
            assertNotEquals("address 1", world.host.registered?.address)
        }

    @Test
    fun `turned off without a link, the host is told over the next one`() =
        runTest {
            val world = World(this)
            world.setUp().does { linked(null) }.turns(false)
            assertTrue("Google needs no link", world.google.works.isEmpty())
            assertEquals(0, world.host.timesEnded)
            world.starts().linked()
            assertEquals(1, world.host.timesEnded)
            world.assertNothingLeft()
        }

    @Test
    fun `a push that could not be opened has the phone set up anew over the next link`() =
        runTest {
            val world = World(this)
            world.setUp()
            val later = world.starts().hears { notesSpent("instance 1") }
            assertEquals(NoticesStand.NotConnected, later.stand)
            assertTrue("one that can be opened is shown until then", world.kept.isFor("instance 1"))
            assertEquals("nothing is done yet", setOf("instance 1"), world.google.works.keys)
            assertEquals(on, later.linked().stand)
            world.assertSetUp()
            assertEquals(setOf("instance 2"), world.google.works.keys)
        }

    @Test
    fun `so does an address that the push service ended, and the same one again does not`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            val same = PushAddress("address 1", "key 1", "secret 1")
            app.hears { notesAddress("instance 1", same) }
            assertEquals(on, app.stand)
            app.hears { notesAddress("another instance", null) }
            assertEquals(on, app.stand)
            app.hears { notesAddress("instance 1", null) }
            assertEquals(NoticesStand.NotConnected, app.stand)
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
            assertEquals(setOf("instance 2"), world.google.works.keys)
        }

    @Test
    fun `another address that the push service says is told, and it is not asked again`() =
        runTest {
            for (isFound in listOf(false, true)) {
                val world = World(this)
                val app = world.setUp()
                val now = world.google.changes("instance 1")
                app.hears { notesAddress("instance 1", now) }
                assertEquals("the host has none that works", NoticesStand.NotConnected, app.stand)
                assertTrue("what still comes is shown", world.kept.isFor("instance 1"))
                if (isFound) world.host.findsItDead()
                assertEquals(on, app.linked().stand)
                world.assertSetUp("the host found the one before dead: $isFound")
                assertEquals(now.address, world.host.registered?.address)
                assertEquals(1, world.google.asked)
                assertEquals(setOf("address 1"), world.google.dead)
                assertEquals(2, world.host.told.size)
            }
        }

    @Test
    fun `after a push that could not be opened another address changes nothing`() =
        runTest {
            val world = World(this)
            val app = world.setUp()
            app.hears { notesSpent("instance 1") }
            val now = world.google.changes("instance 1")
            app.hears { notesAddress("instance 1", now) }
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
            assertEquals(setOf("instance 2"), world.google.works.keys)
        }

    /** The one that somebody waited for is written a moment after it came, and another may come between. */
    @Test
    fun `of two addresses that come one after the other the last one counts`() {
        val first = PushAddress("the first", "key", "secret")
        val last = PushAddress("the last", "key", "secret")
        val place = Place(Instance("one", A_KEY))
        assertSame(first, place.with(first).address)
        assertSame(last, place.with(first).hearsOf(last).address)
        assertSame(last, place.hearsOf(last).with(first).address)
    }

    /** The push service says so between the two steps, for which only the rule itself is quick enough. */
    @Test
    fun `an address that is spent before the host was told is not told`() {
        val said = PushStood.Stands(on = true, key = A_KEY, registered = false)
        val address = PushAddress("address", "key", "secret")
        val place = Place(Instance("one", A_KEY)).with(address)
        val kept = KeptNotices(isOn = true, place = place)
        assertTrue(kept.next(said, emptySet()) { "another" } is Step.Tells)
        val spent = kept.at("one") { hearsOf(null) }
        assertTrue(spent.next(said, emptySet()) { "another" } is Step.Rests)
        val goes = spent.heard(said, "1").next(said, emptySet()) { "another" }
        assertEquals("one", (goes as Step.GivesUp).instance.name)
    }

    @Test
    fun `what the disk does not take is not done, and done over the next link`() =
        runTest {
            val world = World(this)
            val app = world.starts().linked()
            world.disk.isFull = true
            assertEquals("the switch stays as it was", NoticesStand.Off, app.turns(true).stand)
            world.disk.isFull = false
            world.google.says = {
                world.disk.isFull = true
                null
            }
            app.turns(true)
            assertEquals("the host is not told what is not kept", 0, world.host.told.size)
            world.google.says = { null }
            world.disk.isFull = false
            assertEquals(on, app.linked().stand)
            world.assertSetUp()
        }

    @Test
    fun `the host has said yes before it is kept as told`() =
        runTest {
            val world = World(this)
            var before: HostHas? = null
            world.host.registers = {
                before = world.kept.place?.hostHas
                null
            }
            world.setUp()
            assertEquals(HostHas.Perhaps, before)
            assertEquals(HostHas.Yes, world.kept.place?.hostHas)
            assertEquals(PushDone.Done, world.host.takes(world.host.told.last()))
        }
}
