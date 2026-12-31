package dev.kauneckas.swarmed.notices

import android.app.Application
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A push beside whatever else happens: the end of the app or of its host, and other pushes. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class PushMeanwhileTest : StartsNotices() {
    private val told get() =
        disks
            .getValue(studio.id)
            .now.value.told

    private fun titles() = said().map { it.substringBefore(" | ") }

    /** An app that lives so long has got this push. */
    private fun TestScope.pushed(
        said: Pushed,
        life: Life = Life(),
    ) {
        hosts.kept.value = disks.mapValues { (_, disk) -> disk.by(life) }
        backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) { shows().says(said) }
    }

    @Test
    fun `an app that ends within a push has posted first, and lost is nothing`() =
        runTest {
            var steps = 0
            do {
                val life = Life(steps++)
                android.cancelAll()
                turnedOn(studio)
                pushed(list(1, hedge))
                pushed(list(2, roses), life)
                assertEquals("after $steps", listOf("Water the roses"), titles())
                pushed(list(3, roses, fence))
                val both = listOf("2 sessions wait on Studio", "Water the roses", "Paint the fence")
                assertEquals("after $steps", both, titles())
                assertEquals(3L, told.number)
            } while (life.wasKilled)
            assertEquals("before the write, after it, and not at all", 3, steps)
        }

    @Test
    fun `what was not written as told is posted by the next push, whatever is on the screen`() =
        runTest {
            pushed(list(1))
            pushed(list(2, roses), Life(steps = 0))
            assertEquals(1L, told.number)
            android.cancelAll()
            pushed(list(3, roses))
            assertEquals(listOf("Water the roses"), titles())
        }

    @Test
    fun `a host that is forgotten or turned off while its push is under way leaves nothing`() =
        runBlocking {
            val ends =
                listOf<(KeptNotices) -> KeptNotices>(
                    { it.forgotten() },
                    { it.turned(isOn = false) },
                )
            shows().says(list(1, fence), mac)
            for (end in ends) {
                turnedOn(studio)
                shows().says(Pushed.Sample)
                val real = studio.disk()
                val disk =
                    object : NoticesDisk by real {
                        override suspend fun change(does: (KeptNotices) -> KeptNotices): Boolean {
                            real.change(end)
                            return real.change(does)
                        }
                    }
                shows().says(studio.id, disk, studio.instance(), list(1, roses, hedge))
                assertEquals(listOf("Paint the fence"), titles())
                assertEquals(LastTold.Nothing, told)
            }
        }

    /** On threads of their own. Whichever comes first, the newest list of each host is there at the end. */
    @Test
    fun `pushes at the same moment go one after the other, of one host and of two`() = atOnce()

    private fun atOnce(threads: CoroutineDispatcher = Dispatchers.IO) {
        val shows = shows(threads)
        val last = 30L
        runBlocking(threads) {
            for (number in (1..last).shuffled()) {
                for (host in listOf(studio, mac)) {
                    val title = "$number of ${host.name}"
                    val waits = waiting(number, WaitingKind.NeedsYou, title, null to "a task")
                    launch { shows.says(list(number, waits), host) }
                }
            }
        }
        for (host in listOf(studio, mac)) {
            val there = said(host).map { it.substringBefore(" | ") }
            assertEquals("$last of ${host.name}", there.last())
            assertEquals("and the line at most", 0, there.dropLast(1).count { " of " in it })
            val kept = disks.getValue(host.id).now.value
            assertEquals(last, kept.told.number)
        }
    }
}
