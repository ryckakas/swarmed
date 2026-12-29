package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes

/** What becomes of a host that the user removes, and what they hear of it. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class UnpairingTest : StartsHosts() {
    private val Started.names get() = hosts.all.value.map { it.name }

    /** What the user is told: of each host its name, and whether it is being asked. */
    private val Started.told get() =
        hosts.removed.now.value
            .map { it.name to it.isAsked }

    private val nothing = emptyList<Pair<String, Boolean>>()
    private val asks = listOf("Studio" to true)
    private val mayBeListed = listOf("Studio" to false)

    /** The app with the Mac and the Studio, which is shown, and without what was asked until now. */
    private suspend fun TestScope.two(app: Started) {
        app.pairs(mac, "Mac")
        app.pairs(studio)
        runCurrent()
        app.rust.calls.clear()
    }

    /** The next start of the app, which has the Studio by its key and by that of a try, too. */
    private suspend fun TestScope.withTwoKeys(first: Started): Started {
        two(first)
        safe.opens = false
        val app = Started(this)
        app.tries(studio).failed(PairFailed.NotKnown)
        safe.opens = true
        app.hosts.tryAgain()
        runCurrent()
        assertNotNull(studio.kept()?.askedKey)
        return app
    }

    private suspend fun TestScope.unpairs(
        app: Started,
        code: MadeUpCode = studio,
    ) {
        assertTrue(app.hosts.unpair(code.id()))
        runCurrent()
    }

    /** All that the file of the host has, without what each file has. */
    private fun MadeUpCode.fields(): Map<String, String> {
        val fields = JSONObject(File(folder, folder.fileOf(this)).readText())
        val all = fields.keys().asSequence().associateWith { "${fields.get(it)}" }
        return all - setOf("format", "id", "left")
    }

    private val staysToTell =
        mapOf(
            "name" to "Studio",
            "colour" to "green",
            "relays" to "[]",
            "stands" to "unpaired",
            "shown" to "0",
            "removed" to "may_be_listed",
        )

    /** Once nobody is to be told anything of it any more. */
    private val staysSettled = staysToTell + mapOf("name" to "", "removed" to "settled") - "colour"

    @Test
    fun `the host that is shown goes, the next is shown, and the host is asked once`() =
        started { app ->
            two(app)
            val said = CompletableDeferred<Unpaired>()
            app.rust.unpairs = { host ->
                assertArrayEquals(studio.host.id, host.id)
                assertEquals(studio.host.relays, host.relays)
                assertEquals("it is written by then", staysToTell, studio.fields())
                said.await()
            }
            unpairs(app)
            assertEquals("Mac", app.onHost.host.name)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            assertEquals(listOf("Mac"), app.names)
            assertEquals(asks, app.told)
            assertEquals(listOf("0 keeps", "1 unpairs"), app.rust.calls)

            said.complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(nothing, app.told)
            assertEquals(staysSettled, studio.fields())
            assertEquals(listOf("0 keeps", "1 unpairs", "1 closes", "1 is closed"), app.rust.calls)
            assertEquals(nothing, Started(this).told)
        }

    @Test
    fun `one that is not shown is asked once too, and the link that there is goes on`() =
        started { first ->
            first.pairs(studio)
            first.pairs(mac, "Mac")
            val app = Started(this)
            app.rust.unpairs = { Unpaired.OffTheList }
            val shown = app.onHost
            unpairs(app)
            assertSame(shown, app.onHost)
            assertEquals(listOf("Mac"), app.names)
            assertEquals(nothing, app.told)
            val calls = listOf("0 keeps", "1 unpairs", "1 closes", "1 is closed")
            assertEquals(calls, app.rust.calls)
            advanceTimeBy(10.minutes)
            assertEquals("never again", calls, app.rust.calls)
        }

    /** Its phone is to be closed later, since another was paired. By then it asks its host. */
    @Test
    fun `one that was shown a moment ago is asked all the same`() =
        started { app ->
            val said = CompletableDeferred<Unpaired>()
            app.rust.unpairs = { said.await() }
            app.pairs(studio)
            app.pairs(mac, "Mac")
            unpairs(app)
            assertEquals(asks, app.told)
            assertEquals(0, app.rust.phones[0].closed)
            said.complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(nothing, app.told)
        }

    @Test
    fun `without the last one nobody is shown`() =
        started { app ->
            app.pairs(studio)
            app.rust.unpairs = { Unpaired.OffTheList }
            unpairs(app)
            assertSame(Shown.Nobody, app.shown)
            assertEquals(emptyList<String>(), app.names)
            assertSame(Shown.Nobody, Started(this).shown)
            assertEquals("its colour is free", HostColour.Blue, app.pairs(mac).colour)
        }

    @Test
    fun `the next one is the one that a start would show`() =
        started { app ->
            val rack = MadeUpCode(3)
            app.pairs(rack, "Rack")
            two(app)
            app.hosts.show(rack.id())
            app.hosts.show(studio.id())
            unpairs(app)
            assertEquals("Rack", app.onHost.host.name)
            assertEquals("Rack", Started(this).onHost.host.name)
            app.hosts.show(mac.id())
            assertEquals("Mac", Started(this).onHost.host.name)
        }

    @Test
    fun `whatever the host says but that, the user is told until they read it`() {
        for (said in listOf(Unpaired.NotConfirmed, Broke("unpair.rs:1"))) {
            started { app ->
                two(app)
                app.rust.unpairs = { said }
                unpairs(app)
                assertEquals("$said", mayBeListed, app.told)
                assertEquals("its key is let go", 1, app.rust.phones[1].closed)
                val next = Started(this)
                assertEquals("$said, at the next start", mayBeListed, next.told)
                assertEquals("nobody is asked again", 1, next.rust.calls.size)
                next.hosts.removed.isRead(studio.id())
                assertEquals(nothing, next.told)
                assertEquals(staysSettled, studio.fields())
                assertEquals(nothing, Started(this).told)
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `a host that said that the phone is not paired goes without a call or a note`() =
        started { app ->
            two(app)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            app.rust.calls.clear()
            val told = everythingTold(app)
            unpairs(app)
            assertEquals("Mac", app.onHost.host.name)
            assertEquals(listOf("Mac"), app.names)
            assertEquals(listOf(emptyList<RemovedHost>()), told)
            assertEquals(listOf("0 keeps"), app.rust.calls)
            assertEquals(staysSettled, studio.fields())
        }

    /** The host's user may have said yes to it, and nobody has heard of that. */
    @Test
    fun `one that is being asked anew leaves a note, and no key`() =
        started { app ->
            two(app)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            app.tries(studio).failed(PairFailed.NotKnown)
            runCurrent()
            app.rust.calls.clear()
            unpairs(app)
            assertEquals(mayBeListed, app.told)
            assertFalse("${app.rust.calls}", app.rust.calls.any { "unpairs" in it })
            assertEquals(staysToTell, studio.fields())
        }

    /** The host takes off the phone with the key that it asked by, and says nothing of the other. */
    @Test
    fun `off the list by one key says nothing of that of a try, which the host may know too`() =
        started { first ->
            val app = withTwoKeys(first)
            app.rust.unpairs = { Unpaired.OffTheList }
            unpairs(app)
            assertTrue("${app.rust.calls}", app.rust.calls.any { "unpairs" in it })
            assertEquals(mayBeListed, app.told)
            assertEquals(staysToTell, studio.fields())
            app.hosts.removed.isRead(studio.id())
            assertEquals(nothing, app.told)
        }

    /** The disk did not let the app forget it yet. */
    @Test
    fun `one that is not paired and not yet forgotten is not asked either`() =
        started { app ->
            two(app)
            val inTheWay = studio.blocked()
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            inTheWay.freed()
            unpairs(app)
            assertEquals(nothing, app.told)
            assertFalse("${app.rust.calls}", app.rust.calls.any { "unpairs" in it })
            advanceTimeBy(5.minutes)
            assertEquals(staysSettled, studio.fields())
        }

    /** It said so of the key that it knew the phone by, and may have had a yes to the other since. */
    @Test
    fun `one that is not yet forgotten leaves a note where a try is open, without a call`() =
        started { first ->
            val app = withTwoKeys(first)
            val inTheWay = studio.blocked()
            app.rust.links
                .last()
                .says(revoked)
            runCurrent()
            inTheWay.freed()
            assertNotNull("it is whole still", studio.kept()?.key)
            assertNotNull(studio.kept()?.askedKey)
            unpairs(app)
            assertEquals(mayBeListed, app.told)
            assertFalse("${app.rust.calls}", app.rust.calls.any { "unpairs" in it })
            advanceTimeBy(5.minutes)
            assertEquals(staysToTell, studio.fields())
        }

    @Test
    fun `one whose key cannot be read leaves a note, and is not asked`() =
        started { first ->
            two(first)
            safe.opens = false
            val app = Started(this)
            assertTrue(app.shown is Shown.KeyUnreadable)
            val told = everythingTold(app)
            unpairs(app)
            assertEquals(mayBeListed, app.told)
            assertEquals("it never said that it asks", 2, told.size)
            assertEquals(emptyList<String>(), app.rust.calls)
            assertEquals(staysToTell, studio.fields())
        }

    @Test
    fun `without a network, or with the app behind another, nobody is asked`() =
        started { app ->
            two(app)
            wanted.value = wanted.value.copy(isUp = false)
            runCurrent()
            val told = everythingTold(app)
            unpairs(app)
            assertEquals(mayBeListed, app.told)
            assertEquals("it never said that it asks", 2, told.size)
            assertEquals(1, app.rust.phones[1].closed)
            wanted.value = Wanted(isUp = true, times = 9, visits = 9)
            advanceTimeBy(10.minutes)
            assertEquals(mayBeListed, app.told)
            assertFalse("${app.rust.calls}", app.rust.calls.any { "unpairs" in it })
        }

    @Test
    fun `the asking is given up as a link would rest`() =
        started { app ->
            two(app)
            unpairs(app)
            assertEquals(asks, app.told)
            app.hosts.removed.isRead(studio.id())
            assertEquals("there was nothing to read yet", asks, app.told)
            wanted.value = Wanted(isUp = true, times = 2, visits = 1)
            runCurrent()
            assertEquals("another network does not end it", asks, app.told)
            wanted.value = Wanted(isUp = false, times = 2, visits = 1)
            runCurrent()
            assertEquals(mayBeListed, app.told)
            assertEquals(1, app.rust.phones[1].closed)
            wanted.value = Wanted(isUp = true, times = 3, visits = 2)
            runCurrent()
            assertEquals(1, app.rust.calls.count { "unpairs" in it })
        }

    /** The app may be killed at any moment of it, and starts from its files alone then. */
    @Test
    fun `an app that ends while the host is asked says at its next start that it may be listed`() =
        started { app ->
            two(app)
            unpairs(app)
            val next = Started(this)
            assertEquals(mayBeListed, next.told)
            assertEquals(listOf("Mac"), next.names)
            assertEquals("Mac", next.onHost.host.name)
            assertEquals("only the shown one is called", listOf("0 keeps"), next.rust.calls)
        }

    @Test
    fun `a disk that does not take it leaves all as it was, and nobody is asked`() =
        started { app ->
            two(app)
            val inTheWay = studio.blocked()
            val before = studio.kept()?.written()
            val shown = app.onHost
            assertFalse(app.hosts.unpair(studio.id()))
            assertSame(shown, app.onHost)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            assertEquals(listOf("Mac", "Studio"), app.names)
            assertEquals(nothing, app.told)
            assertEquals(emptyList<String>(), app.rust.calls)
            advanceTimeBy(10.minutes)
            assertEquals("nor is it tried later", before, studio.kept()?.written())

            inTheWay.freed()
            app.hosts.show(mac.id())
            val again = studio.blocked()
            assertFalse(app.hosts.unpair(studio.id()))
            assertEquals("nor one that is not shown", listOf("Mac", "Studio"), app.names)
            again.freed()
            app.rust.unpairs = { Unpaired.OffTheList }
            unpairs(app)
            assertEquals(listOf("Mac"), app.names)
        }

    @Test
    fun `an answer that the disk does not take counts at once, and is saved later`() =
        started { app ->
            two(app)
            val said = CompletableDeferred<Unpaired>()
            app.rust.unpairs = { said.await() }
            unpairs(app)
            val inTheWay = studio.blocked()
            said.complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(nothing, app.told)
            assertEquals("rather too much than too little", mayBeListed, Started(this).told)
            inTheWay.freed()
            advanceTimeBy(2.minutes)
            assertEquals(nothing, Started(this).told)
        }

    @Test
    fun `it is not counted anywhere, and unpairing it again does nothing`() =
        started { app ->
            two(app)
            unpairs(app)
            val calls = app.rust.calls.toList()
            assertEquals(setOf(mac.id().hashed()), app.hosts.namesInUse())
            assertTrue(app.hosts.unpair(studio.id()))
            assertTrue("one that it never had", app.hosts.unpair(MadeUpCode(9).id()))
            app.hosts.show(studio.id())
            val described = app.hosts.describe(studio.id(), "Attic", HostColour.Berry)
            assertSame(Saved.Not, described)
            assertEquals("Mac", app.onHost.host.name)
            assertEquals(asks, app.told)
            assertEquals(calls, app.rust.calls)
            assertEquals("green is free", HostColour.Green, app.pairs(MadeUpCode(3)).colour)
        }

    @Test
    fun `a host that is being paired with is removed once that has ended, however it does`() {
        val ends: List<suspend (Attempt) -> Unit> =
            listOf(
                { it.failed(PairFailed.Stopped) },
                { it.failed(PairFailed.Used) },
                { assertTrue(it.paired() is Saved.Yes) },
            )
        for (end in ends) {
            started { app ->
                two(app)
                val attempt = app.tries(studio)
                val isGone = async { app.hosts.unpair(studio.id()) }
                advanceTimeBy(1.hours)
                assertFalse("it waits", isGone.isCompleted)
                assertEquals(EntryStands.Paired, studio.kept()?.stands)
                assertEquals(listOf("Mac", "Studio"), app.names.sorted())
                assertEquals("its phone is left alone", emptyList<String>(), app.rust.calls)
                // Whoever waits keeps nobody out.
                assertTrue(app.hosts.describe(mac.id(), "Mini", HostColour.Berry) is Saved.Yes)
                end(attempt)
                assertTrue(isGone.await())
                runCurrent()
                assertEquals(listOf("Mini"), app.names)
                assertNull(studio.kept()?.key)
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `it waits for the last of several tries, and says no where the disk is full`() =
        started { app ->
            two(app)
            val first = app.tries(studio)
            val second = app.tries(studio)
            val isGone = async { app.hosts.unpair(studio.id()) }
            first.failed(PairFailed.Stopped)
            runCurrent()
            assertFalse(isGone.isCompleted)
            val disk = studio.blocked()
            second.failed(PairFailed.Stopped)
            assertFalse(isGone.await())
            assertEquals(listOf("Mac", "Studio"), app.names.sorted())
            disk.freed()
            unpairs(app)
            assertEquals(listOf("Mac"), app.names)
        }

    @Test
    fun `the next one is not taken from its pairing either`() =
        started { app ->
            two(app)
            val attempt = app.tries(mac)
            attempt.phone.pair(mac, "a phone")
            app.rust.calls.clear()
            unpairs(app)
            assertEquals("Mac", app.onHost.host.name)
            assertNull(app.onHost.link.value)
            assertEquals("its phone is left alone", listOf("1 unpairs"), app.rust.calls)
            attempt.failed(PairFailed.Stopped)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
        }

    @Test
    fun `the file goes once there is nothing to tell and nothing to delete, whichever is last`() {
        for (isReadFirst in listOf(true, false)) {
            started { app ->
                two(app)
                unpairs(app)
                val next = Started(this)
                val left = next.hosts.profilesLeft.names()
                assertEquals(1, left.size)
                val reads = suspend { next.hosts.removed.isRead(studio.id()) }
                val deletes = suspend { next.hosts.profilesLeft.areGone(left) }
                val steps = if (isReadFirst) listOf(reads, deletes) else listOf(deletes, reads)
                steps.first()()
                assertNotNull(studio.kept())
                assertEquals(listOf("Mac"), next.names)
                steps.last()()
                assertNull(studio.kept())
                assertEquals(1, folder.list()?.size)
                assertEquals("Studio", next.pairs(studio).name)
                folder.deleteRecursively()
            }
        }
    }

    /** From an app that knew nothing of this, and took it for one that is not paired. */
    @Test
    fun `a file that an older app left without use goes at the start`() =
        started { app ->
            two(app)
            app.rust.unpairs = { Unpaired.OffTheList }
            unpairs(app)
            val file = File(folder, folder.fileOf(studio))
            file.writeText(JSONObject(file.readText()).apply { remove("left") }.toString())
            assertEquals(listOf("Mac"), Started(this).names)
            assertFalse(file.exists())
        }

    @Test
    fun `paired anew while the host is asked, it hears nothing of what is said of the old key`() {
        val answers = listOf(Unpaired.OffTheList, Unpaired.NotConfirmed, Broke("unpair.rs:1"))
        for (late in answers) {
            started { app ->
                two(app)
                val said = CompletableDeferred<Unpaired>()
                app.rust.unpairs = { said.await() }
                unpairs(app)
                val attempt = app.tries(studio)
                assertNull("it is new to the user", attempt.known)
                assertFalse(attempt.key().contentEquals(app.rust.phones[1].key))
                val calls = listOf("0 keeps", "1 unpairs", "1 closes", "1 is closed")
                assertEquals("the old phone is closed first", calls, app.rust.calls)
                assertEquals("nobody is asked any more", mayBeListed, app.told)
                said.complete(late)
                runCurrent()
                assertEquals("$late", mayBeListed, app.told)
                assertEquals("the new one is left alone", 0, app.rust.phones[2].closed)

                attempt.numberCame("Workshop")
                assertTrue(attempt.paired() is Saved.Yes)
                assertEquals(nothing, app.told)
                assertEquals("Workshop", app.onHost.host.name)
                assertEquals(Stands.Paired, app.onHost.host.stands)
                assertFalse("removed" in studio.fields())
                val next = Started(this)
                assertEquals("Workshop", next.onHost.host.name)
                assertEquals(nothing, next.told)
                folder.deleteRecursively()
            }
        }
    }

    /** The answer is there, and has not been taken yet as the new pairing begins. */
    @Test
    fun `an answer that is on its way as the new pairing begins says nothing of it either`() =
        started { app ->
            two(app)
            val said = CompletableDeferred<Unpaired>()
            app.rust.unpairs = { said.await() }
            unpairs(app)
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
                app.hosts.ready(studio)
            }
            said.complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(mayBeListed, app.told)
            assertNotNull(studio.kept()?.askedKey)
            assertEquals(0, app.rust.phones[2].closed)
        }

    @Test
    fun `a new key that cannot be kept leaves the asking alone`() =
        started { app ->
            two(app)
            val said = CompletableDeferred<Unpaired>()
            app.rust.unpairs = { said.await() }
            unpairs(app)
            safe.seals = false
            assertSame(Ready.KeyNotKept, app.hosts.ready(studio))
            assertEquals(asks, app.told)
            said.complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(nothing, app.told)
        }

    @Test
    fun `a try that ends without a yes leaves the note and what is to be deleted`() {
        val endings = everyPairFailed.associateWith { it.isFinal() }
        for ((ending, isFinal) in endings) {
            started { app ->
                two(app)
                app.rust.unpairs = { Unpaired.NotConfirmed }
                unpairs(app)
                val before = checkNotNull(studio.kept())
                val attempt = app.tries(studio)
                attempt.numberCame("Workshop")
                assertEquals("while it is asked", mayBeListed, app.told)
                attempt.failed(ending)
                runCurrent()
                val after = checkNotNull(studio.kept())
                assertEquals("$ending", mayBeListed, app.told)
                assertEquals("$ending", before.left, after.left)
                assertEquals("$ending", !isFinal, after.askedKey != null)
                if (isFinal) assertEquals("$ending", before.written(), after.written())
                assertEquals(listOf("Mac"), app.names)

                now += 8.days.inWholeMilliseconds
                val next = Started(this)
                assertEquals("$ending, a week later", mayBeListed, next.told)
                assertEquals(before.written(), studio.kept()?.written())
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `a try may end after everything else of the host is over, and its file goes then`() =
        started { first ->
            two(first)
            first.rust.unpairs = { Unpaired.OffTheList }
            unpairs(first)
            val app = Started(this)
            val attempt = app.tries(studio)
            app.hosts.profilesLeft.areGone(app.hosts.profilesLeft.names())
            assertNotNull("the key of the try is in it", studio.kept()?.askedKey)
            attempt.failed(PairFailed.Refused)
            runCurrent()
            assertNull(studio.kept())
        }

    @Test
    fun `two are asked beside each other, each for itself`() =
        started { app ->
            app.pairs(MadeUpCode(3), "Rack")
            two(app)
            val said = listOf(mac, studio).associate { it.id() to CompletableDeferred<Unpaired>() }
            app.rust.unpairs = { said.getValue(HostId(it.id)).await() }
            unpairs(app, mac)
            unpairs(app)
            assertEquals(listOf("Mac" to true, "Studio" to true), app.told)
            said.getValue(mac.id()).complete(Unpaired.NotConfirmed)
            runCurrent()
            assertEquals(listOf("Mac" to false, "Studio" to true), app.told)
            said.getValue(studio.id()).complete(Unpaired.OffTheList)
            runCurrent()
            assertEquals(listOf("Mac" to false), app.told)
            assertEquals("Rack", app.onHost.host.name)
        }

    /** The screens begin with what [RemovedHosts.now] has, and hear each change of it. */
    private fun TestScope.everythingTold(app: Started): List<List<RemovedHost>> {
        val told = mutableListOf<List<RemovedHost>>()
        backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            app.hosts.removed.now
                .toList(told)
        }
        return told
    }
}
