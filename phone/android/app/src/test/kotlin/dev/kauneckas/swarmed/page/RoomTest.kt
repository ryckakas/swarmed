package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.lang.ref.WeakReference
import kotlin.time.Duration.Companion.seconds

/** How much of the app's memory goes to what its pages send and are sent, by how much there is. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class RoomTest : StartsPages() {
    @Test
    fun `it goes by what Android gives the app, and never beyond what it was`() {
        val expected =
            mapOf(64 to (16 to 8), 128 to (32 to 16), 256 to (64 to 32), 512 to (64 to 32))
        for ((heap, most) in expected) {
            val (held, waiting) = most
            assertEquals("$heap", held * MB, Room.mostHeld(heap * MB))
            assertEquals("$heap", waiting * MB, PageCalls.mostWaiting(heap * MB))
        }
    }

    @Test
    fun `a conversation of many megabytes gets through on a phone with little memory`() =
        bridged(SMALL_HEAP) { app ->
            val conversation = "\"${"word ".repeat(4 * MB.toInt())}\""
            app.link.answers = { said(conversation) }
            val page = app.opens()
            page.reads(1)
            passes()
            assertTrue(page.isOver(1))
            assertEquals("200 $conversation", page.of(1))
        }

    @Test
    fun `the largest body gets through there too, though the app reads none of it meanwhile`() =
        bridged(SMALL_HEAP) { app ->
            val page = app.opens()
            // Every second letter is written as two in the message.
            val piece = "a\"".repeat(PIECE / 2)
            // It is all said before the app gets to read.
            page.asks(1, "/api/call/a", body = List(Body.LARGEST / PIECE) { piece })
            assertEquals("200 null", page.of(1))
        }

    @Test
    fun `each answer is asked for with what is left, and a refusal has its words even without`() =
        bridged(SMALL_HEAP) { app ->
            val most = Room.mostHeld(SMALL_HEAP)
            val page = app.opens()
            page.takes = false
            // The last leaves less than any answer may always have.
            val sizes = listOf(20 * MB, 11 * MB, MB - 1_000)
            for ((at, size) in sizes.withIndex()) {
                app.link.answers = { Asked.Answered(json(200, "a".repeat(size.toInt()))) }
                page.reads(at + 1L)
            }
            app.link.answers = { Asked.Answered(json(400, "why not")) }
            page.presses(8)
            page.asks(9, "/api", "GET")
            // Each ask holds its own body too, which has two bytes.
            val left = listOf(most - 2, 12 * MB - 4, MB - 6, Room.SMALL, Room.SMALL)
            assertEquals(left, app.link.asked.map { it.atMost })
            assertEquals("400 why not", page.of(8))
            assertEquals("400 why not", page.of(9))

            app.link.answers = { Asked.Answered(json(200, "a".repeat(Room.SMALL.toInt() + 1))) }
            page.reads(10)
            assertEquals("failed", page.of(10))
            page.stops(1)
            app.link.answers = { said("1") }
            page.reads(11)
            val again =
                checkNotNull(
                    app.link.asked
                        .last()
                        .atMost,
                )
            assertTrue("$again", again in 20 * MB..<21 * MB)
        }

    @Test
    fun `of two that were asked for at once and are too much together one is told as too large`() =
        bridged { app ->
            val goesOn = CompletableDeferred<Unit>()
            val large = "a".repeat(Room.mostHeld(LARGE_HEAP).toInt() / 2 + 1)
            app.link.answers = {
                goesOn.await()
                said(large)
            }
            val page = app.opens()
            page.takes = false
            page.reads(1)
            page.presses(2)
            goesOn.complete(Unit)
            runCurrent()
            assertEquals(Delivery.MOST_UNDER_WAY + 1, page.log.count { it.optLong("id") == 1L })
            assertEquals("answer_gone", page.pressOf(2))
        }

    @Test
    fun `of eight that come while the app is busy no two are in memory uncounted`() {
        val link = TestCoroutineScheduler()
        val copies = StandardTestDispatcher(link)
        bridged(TINY_HEAP, copies) { app ->
            val came = HandsOver(copies)
            app.link.answers = { Asked.Answered(came.one()) }
            app.link.comesOf = { CameOf.Done(came.one()) }
            val page = app.opens()
            for (id in 1L..4) page.presses(id, press(id))
            for (id in 5L..6) page.reads(id)
            for (id in 7L..8) page.asks(id, "/api/press", press = press(id))
            link.runCurrent()
            // The thread of the pages does nothing from here on, and the link goes on.
            came.all()
            link.runCurrent()
            assertEquals(ASKS, came.handed)
            // The one that has its place already, beside the one that is just handed over.
            assertEquals("still there as the next one came", 1, came.mostBefore)
            assertEquals("", page.of(1))

            runCurrent()
            assertEquals("200 ${came.text}", page.of(1))
            assertEquals(List(3) { "answer_gone" }, (2L..4).map(page::pressOf))
            assertEquals(List(2) { "failed" }, (5L..6).map(page::of))
            assertEquals(List(2) { "answer_gone" }, (7L..8).map(page::pressOf))
            assertAllIsLeft(app, link)
        }
    }

    @Test
    fun `what comes for a page that is gone takes no room`() {
        val link = TestCoroutineScheduler()
        val copies = StandardTestDispatcher(link)
        bridged(TINY_HEAP, copies) { app ->
            for (goneBefore in listOf(true, false)) {
                val came = HandsOver(copies)
                app.link.answers = { Asked.Answered(came.one()) }
                val page = app.opens()
                page.presses(1, press("$goneBefore"))
                link.runCurrent()
                if (goneBefore) page.calls.close()
                if (goneBefore) runCurrent()
                came.all()
                link.runCurrent()
                if (!goneBefore) page.calls.close()
                runCurrent()
                assertEquals(1, came.handed)
                assertAllIsLeft(app, link)
            }
        }
    }

    @Test
    fun `documents for frames come two at a time, in the order in which they were asked for`() =
        runTest {
            val room = Room(Memory(MB, StandardTestDispatcher(testScheduler)))
            val order = mutableListOf<String>()
            repeat(5) { number ->
                launch {
                    room.view {
                        order += "$number begins"
                        delay(1.seconds)
                        order += "$number is there"
                    }
                }
            }
            runCurrent()
            assertEquals(listOf("0 begins", "1 begins"), order)
            advanceUntilIdle()
            assertEquals(List(5) { "$it" }, order.filter { "begins" in it }.map { it.take(1) })
            assertEquals("three times a second", 3_000, currentTime)
        }

    @Test
    fun `a document has ten seconds from its turn on, however long it waited for that`() =
        runTest {
            val room = Room(Memory(MB, StandardTestDispatcher(testScheduler)))
            val slow = List(4) { async { room.view { delay(11.seconds).let { "late" } } } }
            val last = async { room.view { delay(9.seconds).let { "in time" } } }
            assertEquals(List(4) { null }, slow.awaitAll())
            assertEquals(20_000, currentTime)
            assertEquals("in time", last.await())
        }

    @Test
    fun `a page's calls and what its frames show leave the host's places to the UI's files`() {
        assertEquals(16, Room.CALLS + Room.VIEWS + Fetching.AT_ONCE)
    }

    @Test
    fun `a refusal with more words than there is room for does not say that the press was done`() =
        bridged(TINY_HEAP) { app ->
            val words = "a".repeat(Room.mostHeld(TINY_HEAP).toInt() + 1)
            app.link.comesOf = { CameOf.Refused(503, words) }
            val page = app.opens()
            page.asks(1, "/api/press", press = PRESS)
            assertEquals("failed", page.of(1))
        }

    /** Asks once more, and sees that the answer may have all there is. */
    private fun TestScope.assertAllIsLeft(
        app: Bridged,
        link: TestCoroutineScheduler,
    ) {
        app.link.answers = { said("1") }
        val page = app.opens()
        page.reads(1)
        link.runCurrent()
        runCurrent()
        assertEquals("200 1", page.of(1))
        val last = app.link.asked.last()
        // But for the two bytes that it asked with.
        assertEquals(Room.mostHeld(TINY_HEAP) - 2, last.atMost)
    }

    /**
     * Hands over an answer of nearly all that there is room for, as the link does: each is new, and
     * is made where the link copies.
     */
    private class HandsOver(
        private val copies: CoroutineDispatcher,
    ) {
        val text = "a".repeat((Room.mostHeld(TINY_HEAP) * 3 / 4).toInt())
        private val before = mutableListOf<WeakReference<ByteArray>>()

        /** One for each, since those who wait for the same one hold on to each other. */
        private val waiting = mutableListOf<CompletableDeferred<Unit>>()

        val handed get() = before.size

        /** How many of those before were still in memory as another one came, at most. */
        var mostBefore = 0
            private set

        /** Has the host answer all that was asked. */
        fun all() = waiting.forEach { it.complete(Unit) }

        suspend fun one(): Answer =
            withContext(copies) {
                CompletableDeferred<Unit>().also(waiting::add).await()
                System.gc()
                mostBefore = maxOf(mostBefore, before.count { it.get() != null })
                json(200, text).also { before += WeakReference(it.body) }
            }
    }

    private companion object {
        const val MB = 1024L * 1024
        const val SMALL_HEAP = 128 * MB

        /** Eight answers of nearly its room are not much for the computer that runs the tests. */
        const val TINY_HEAP = 16 * MB
        const val ASKS = 8
    }
}
