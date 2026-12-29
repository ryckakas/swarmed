package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** How often the disk is asked for something, and what is known of it meanwhile. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class DraftsDiskTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val made = MadeUpFiles()

    private fun fileOf(name: String): DraftsFile {
        val folder = temporary.root.resolve(name).apply { mkdirs() }
        return DraftsFile(folder, StartedApp.HOST, "a profile", made.safe)
    }

    /** The texts of one host, over one file that is written in [scope]. */
    private inner class Texts(
        scope: CoroutineScope,
        name: String = "host",
    ) {
        private val file = fileOf(name)
        val disk = DraftsDisk(file, scope)
        val drafts = KeptDrafts(disk, scope, made::now)
        val page = drafts.meets()

        /** What is in the file, by its place, as far as it can be read. */
        val found get() = file.takeIf { it.isThere }?.read()?.associate { it.place to it.text }

        /** All that a page can say without end. */
        fun saysMuch() =
            repeat(MANY) {
                page.has(MESSAGE, "$it")
                page.has(OTHER, "$it")
                page.has(OTHER, null)
                drafts.writesNow()
            }
    }

    private fun held(does: suspend TestScope.(Texts, HeldDisk) -> Unit) =
        runTest {
            val disk = HeldDisk(StandardTestDispatcher(testScheduler))
            val texts = Texts(CoroutineScope(backgroundScope.coroutineContext + disk))
            runCurrent()
            does(texts, disk)
        }

    @Test
    fun `however much is said while the disk is held up, one write waits and has the last of it`() =
        held { texts, disk ->
            disk.holds()
            texts.saysMuch()
            texts.page.has(MESSAGE, "the last")
            val presses = List(100) { launch { texts.drafts.settles() } }
            runCurrent()
            assertEquals(1, disk.waits)
            assertFalse(presses.any { it.isCompleted })
            disk.goesOn()
            runCurrent()
            assertTrue(presses.all { it.isCompleted })
            assertEquals(1, made.safe.lengths.size)
            assertEquals(mapOf(MESSAGE to "the last"), texts.found)
        }

    @Test
    fun `a write that waits is for a press too once one waits for it`() =
        held { texts, disk ->
            texts.page.has(MESSAGE, "Please")
            runCurrent()
            disk.holds()
            texts.page.has(MESSAGE, "Please, and sent")
            val press = launch { texts.drafts.settles() }
            texts.drafts.writesNow()
            runCurrent()
            assertEquals(1, disk.waits)
            made.safe.seals = false
            disk.goesOn()
            runCurrent()
            assertTrue(press.isCompleted)
            assertEquals("no text without its mark", null, texts.found)
        }

    /** On real threads, since the write that is under way holds up its own. */
    @Test
    fun `beside the write that is under way one more waits, and a press comes after both`() =
        runBlocking(Dispatchers.IO) {
            val job = Job()
            val texts = Texts(CoroutineScope(job + Dispatchers.IO))
            val begun = CountDownLatch(1)
            val goesOn = CountDownLatch(1)
            made.safe.before = {
                begun.countDown()
                goesOn.await()
            }
            texts.page.has(MESSAGE, "the first")
            assertTrue(begun.await(10, TimeUnit.SECONDS))
            texts.saysMuch()
            texts.page.has(MESSAGE, "the last")
            val press = launch { texts.drafts.settles() }
            // With what waits for the next change, and the pause after the write.
            assertTrue(job.children.count() <= 4)
            assertFalse(press.isCompleted)
            goesOn.countDown()
            press.join()
            assertEquals(mapOf(MESSAGE to "the last"), texts.found)
            assertEquals(2, made.safe.lengths.size)
            job.cancel()
        }

    private companion object {
        const val MESSAGE = "1/message/12"
        const val OTHER = "1/new-task/Garden shed"
        const val MANY = 10_000
    }
}
