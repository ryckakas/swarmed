package dev.kauneckas.swarmed.notices

import android.app.Application
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.UnreadHosts
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Which notices are on the screen, whatever comes and in whichever order. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class ShowsNoticesTest : StartsNotices() {
    private fun titles(host: KnownHost? = null) = said(host).map { it.substringBefore(" | ") }

    @Test
    fun `each list takes the place of the one before, and an empty one takes all away`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses))
            assertEquals("one alone has no line over it", listOf("Water the roses"), titles())
            shows.says(list(2, roses, hedge))
            val both = listOf("2 sessions wait on Studio", "Water the roses", "Trim the hedge")
            assertEquals(both, titles())
            shows.says(list(3, hedge))
            assertEquals(listOf("1 session waits on Studio", "Trim the hedge"), titles())
            shows.says(list(4))
            assertEquals(emptyList<String>(), titles())
        }

    @Test
    fun `the line says how many more wait than have a notice`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, more = 3))
            assertEquals(
                "1 session waits on Studio | and 3 more | Studio, and 3 more",
                said().first(),
            )
            shows.says(list(2, roses, more = 0))
            assertEquals("1 session waits on Studio | Studio", said().first())
        }

    @Test
    fun `each host has its own, and one says nothing of the other`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, hedge))
            shows.says(list(1, roses), mac)
            shows.says(list(2), studio)
            assertEquals(listOf("Water the roses"), titles())
            assertEquals(1, onScreen(mac).size)
        }

    @Test
    fun `only what is new is heard`() =
        runBlocking {
            val shows = shows()
            val still = waiting(20, WaitingKind.Finished, "Quiet", null to "quiet", quiet = true)
            shows.says(list(1, roses, still))
            assertEquals(listOf(false, true, false), onScreen().map { it.hasSound })
            start = 2
            android.cancelAll()
            shows.says(list(2, roses, hedge))
            assertEquals(listOf(false, false, true), onScreen().map { it.hasSound })
        }

    @Test
    fun `one that the user swiped away stays away as long as the same waits`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses))
            android.cancelAll()
            shows.says(list(2, roses))
            assertEquals(emptyList<String>(), titles())
            shows.says(list(3, roses, hedge))
            assertEquals(listOf("Trim the hedge"), titles())
        }

    @Test
    fun `a push that comes late changes nothing`() =
        runBlocking {
            val shows = shows()
            shows.says(list(5, roses))
            shows.says(list(4, hedge))
            shows.says(list(5))
            assertEquals(listOf("Water the roses"), titles())
        }

    @Test
    fun `what came before the app was killed is there once more, rather than never`() =
        runBlocking {
            val disk = disks.getValue(studio.id)
            disk.isFull = true
            shows().says(list(1, roses))
            assertEquals(listOf("Water the roses"), titles())
            assertEquals(LastTold.Nothing, disk.now.value.told)
            disk.isFull = false
            shows().says(list(2, roses))
            assertEquals(listOf("Water the roses"), titles())
            assertEquals(2L, disk.now.value.told.number)
        }

    /** A press takes none away, so one that is not known to be there would stay for good. */
    @Test
    fun `what the disk did not take goes as well, by the next push and by the page`() =
        runBlocking {
            val shows = shows()
            val ends =
                listOf<suspend () -> Unit>(
                    { shows.says(list(2)) },
                    { shows.heldTo(studio.id, studio.disk(), emptySet()) },
                )
            disks.getValue(studio.id).isFull = true
            for (end in ends) {
                shows.says(list(1, roses, hedge))
                assertEquals(3, onScreen().size)
                end()
                assertEquals(emptyList<String>(), titles())
            }
        }

    /** Whoever comes first, the push or the user who turns them off, nothing is left at the end. */
    @Test
    fun `nothing is on the screen of a host whose notices were turned off just now`() {
        for (isPushFirst in listOf(true, false)) {
            runTest {
                turnedOn(studio)
                val shows = shows(StandardTestDispatcher(testScheduler))
                val push =
                    launch(
                        start = CoroutineStart.LAZY,
                    ) { shows.says(list(1, roses, hedge)) }
                if (isPushFirst) push.start()
                val turn =
                    launch {
                        studio.disk().change { it.turned(isOn = false) }
                        shows.othersGo()
                    }
                if (!isPushFirst) turn.join()
                push.start()
                runCurrent()
                push.join()
                assertEquals("push first: $isPushFirst", emptyList<String>(), titles())
            }
        }
    }

    @Test
    fun `those of a host that is gone go, and those of the other stay`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, hedge))
            shows.says(Pushed.Sample)
            shows.says(list(1, roses), mac)
            hosts.kept.value -= studio.id
            shows.othersGo()
            assertEquals(listOf("Water the roses | Needs you, garden / water | Mac"), said())
            hosts.all.value = listOf(mac)
            shows.says(
                studio.id,
                disks.getValue(studio.id).by(Life()),
                studio.instance(),
                list(2, roses),
            )
            assertEquals("a push that was under way", 1, onScreen().size)
        }

    @Test
    fun `those of a host whose file could not be read stay, and those that are off go`() =
        runBlocking {
            val shows = shows()
            val (one, other) = listOf(studio, mac).map { it.id.hashed() }
            val unread =
                listOf(UnreadHosts(setOf(other), setOf(one)), UnreadHosts(null, setOf(one)))
            for (cannotBeRead in unread) {
                listOf(studio, mac).forEach(::turnedOn)
                hosts.kept.value = disks.mapValues { (_, disk) -> disk.by(Life()) }
                for (host in listOf(studio, mac)) shows.says(list(1, roses, hedge), host)
                studio.disk().change { it.turned(isOn = false) }
                hosts.kept.value -= mac.id
                hosts.unread = cannotBeRead
                shows.othersGo()
                assertEquals(emptyList<String>(), said(studio))
                assertEquals("with their line", 3, onScreen(mac).size)
            }
            hosts.unread = UnreadHosts(emptySet(), emptySet())
            shows.othersGo()
            assertEquals(emptyList<String>(), said())
        }

    @Test
    fun `what the page has no more goes, and what it has not is not posted`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, hedge, fence, more = 5))
            onPage[studio.id] = setOf(12, 15, 30, 31)
            shows.heldTo(studio.id, studio.disk(), setOf(12, 15, 30, 31))
            val after = listOf("2 sessions wait on Studio", "Water the roses", "Trim the hedge")
            assertEquals(after, titles())
            assertTrue("two more wait by the page", "and 2 more" in said().first())
            val new = waiting(40, WaitingKind.NeedsYou, "New", null to "new")
            shows.says(list(2, roses, hedge, new, more = 5))
            assertEquals(after, titles())
            onPage.clear()
            shows.says(list(3, roses, hedge, new, more = 5))
            assertTrue("New" in titles())
        }

    @Test
    fun `the page's list alone puts nothing on the screen`() =
        runBlocking {
            shows().heldTo(studio.id, studio.disk(), setOf(12, 15))
            assertEquals(emptyList<String>(), titles())
        }

    @Test
    fun `where nobody can tell what waits it says so, until something can`() =
        runBlocking {
            val shows = shows()
            val something = listOf("Something waits on Studio")
            val ends =
                listOf<suspend () -> Unit>(
                    { shows.says(list(1)) },
                    { shows.heldTo(studio.id, studio.disk(), emptySet()) },
                    { shows.isSeen(studio.id) },
                )
            for (end in ends) {
                shows.says(Pushed.SomethingWaits)
                assertEquals(something, said().map { it.substringAfter("| ") })
                shows.isSeen(mac.id)
                assertEquals(1, onScreen().size)
                end()
                assertEquals(emptyList<String>(), said())
            }
            onPage[studio.id] = emptySet()
            shows.says(Pushed.SomethingWaits)
            assertEquals("the page knows better", emptyList<String>(), said())
        }

    @Test
    fun `a sample is there beside the others, and what a newer host sends is not shown`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses))
            shows.says(Pushed.Sample)
            shows.says(Pushed.Sample)
            assertEquals(2, onScreen().size)
            assertTrue(said().any { it == "Notices from Studio reach this phone." })
            shows.says(Pushed.Unknown)
            assertEquals(2, onScreen().size)
            shows.says(list(2, hedge))
            assertFalse("Water the roses" in titles())
            assertEquals("the sample stays", 2, onScreen().size)
        }
}
