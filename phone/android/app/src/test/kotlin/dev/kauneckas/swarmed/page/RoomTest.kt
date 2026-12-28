package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.rust.Asked
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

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

    private companion object {
        const val MB = 1024L * 1024
        const val SMALL_HEAP = 128 * MB
    }
}
