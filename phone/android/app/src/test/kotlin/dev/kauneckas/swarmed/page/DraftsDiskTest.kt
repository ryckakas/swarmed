package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineDispatcher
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
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread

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
        private val name: String = "host",
    ) {
        val disk = DraftsDisk(fileOf(name), scope)
        val drafts = KeptDrafts(disk, scope, made::now)
        val page = drafts.meets()

        /** What the next start of the app finds, by its place, or null if it can read nothing. */
        val found get() = fileOf(name).read()?.associate { it.place to it.text }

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

    @Test
    fun `once there is another key the text of each host that is there is written again`() =
        held { studio, _ ->
            val den = Texts(backgroundScope, "den")
            val attic = Texts(backgroundScope, "attic")
            for (host in listOf(studio, den, attic)) host.page.has(MESSAGE, "Please")
            attic.page.has(MESSAGE, null)
            runCurrent()
            val before = made.safe.lengths.size
            den.drafts.writesNow()
            runCurrent()
            assertEquals("nothing is new", before, made.safe.lengths.size)

            made.safe.replacesKey()
            assertEquals(listOf(null, null), listOf(studio, den).map { it.found })
            den.drafts.settles()
            assertEquals("before a press", mapOf(MESSAGE to "Please"), den.found)
            studio.drafts.writesNow()
            attic.drafts.settles()
            runCurrent()
            assertEquals(mapOf(MESSAGE to "Please"), studio.found)
            repeat(2) {
                for (host in listOf(studio, den, attic)) host.drafts.settles()
            }
            assertEquals("once each, and none without a text", before + 2, made.safe.lengths.size)
        }

    @Test
    fun `where that fails the user is told, as the text would be lost`() =
        held { texts, _ ->
            texts.page.has(MESSAGE, "Please")
            runCurrent()
            made.safe.replacesKey()
            made.safe.seals = false
            texts.drafts.writesNow()
            runCurrent()
            assertEquals(DraftsDisk.Keeps.No, texts.disk.keeps.value)
            made.safe.seals = true
            texts.drafts.writesNow()
            runCurrent()
            assertEquals(DraftsDisk.Keeps.Yes, texts.disk.keeps.value)
            assertEquals(mapOf(MESSAGE to "Please"), texts.found)
        }

    /** As when a host is forgotten while its files are still being opened, and then paired anew. */
    @Test
    fun `once it was let go it reads nothing and leaves alone what a later pairing has there`() {
        val disk = DraftsDisk(fileOf("host"), CoroutineScope(Job()))
        disk.letGo()
        val folder = temporary.root.resolve("host")
        val anew = DraftsFile(folder, StartedApp.HOST, "a new profile", made.safe)
        for (file in listOf(fileOf("host"), anew)) {
            assertTrue(file.put(listOf(Draft(MESSAGE, "Please", made.now))))
        }
        val there = folder.contents()
        assertEquals(2, there.size)

        assertEquals(emptyMap<String, Draft>(), disk.load())
        assertEquals(there, folder.contents())
        assertFalse(disk.isLost.value)
        assertTrue("and has nothing of it", disk.has(emptyMap()))
    }

    private fun File.contents() = listFiles().orEmpty().associate { it.name to it.readText() }

    /** On real threads, since the write that is under way holds up its own. */
    @Test
    fun `beside the write that is under way one more waits, and a press comes after both`() =
        onThreads { threads ->
            val job = Job()
            val texts = Texts(CoroutineScope(job + threads))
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

    /**
     * On real threads, as a press asks from another one than the disk is written on. What it must never
     * see is there for a moment alone, so this has many tries. Their folder is there only while the
     * file is read, as the computer would take long to have its disk know of each.
     */
    @Test
    fun `the disk is never said to have for sure what it has only been given`() =
        onThreads { _ ->
            val disk = DraftsDisk(fileOf("host"), CoroutineScope(Job()))
            fileOf("host").put(listOf(Draft(MESSAGE, "Please", made.now)))
            val folder = temporary.root.resolve("host")
            val kept = folder.listFiles().orEmpty().single()
            val bytes = kept.readBytes()
            val rounds = AtomicReference<Round?>(Round().apply { maySay = true })
            val wrong = AtomicInteger()
            val seen = AtomicInteger()
            val ask = {
                while (true) {
                    val round = rounds.get() ?: break
                    if (disk.has(emptyMap())) {
                        if (round.maySay) seen.incrementAndGet() else wrong.incrementAndGet()
                    }
                }
            }
            val asking = List(4) { thread(block = ask) }
            repeat(TRIES) {
                folder.mkdirs()
                kept.writeBytes(bytes)
                assertEquals(1, disk.load().size)
                deleteAll(folder)
                val round = Round()
                rounds.set(round)
                disk.write({ DraftsDisk.Wanted(emptyMap(), forPress = false) }) {}
                round.maySay = true
                disk.write({ DraftsDisk.Wanted(emptyMap(), forPress = true) }) {}
            }
            rounds.set(null)
            asking.forEach { it.join() }
            assertEquals(0, wrong.get())
            assertTrue("it did ask", seen.get() > 0)
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.IO,
        does: suspend CoroutineScope.(CoroutineDispatcher) -> Unit,
    ) = runBlocking(threads) { does(threads) }

    /** One try of many. */
    private class Round {
        /** Whether the disk may have it for sure by now. */
        @Volatile
        var maySay = false
    }

    private companion object {
        const val MESSAGE = "1/message/12"
        const val OTHER = "1/new-task/Garden shed"
        const val MANY = 10_000
        const val TRIES = 2_000
    }
}
