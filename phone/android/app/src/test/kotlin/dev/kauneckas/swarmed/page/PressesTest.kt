package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.seconds

/** That a press is made once and goes on to its end, whatever becomes of the page. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PressesTest : StartsPages() {
    private val hello = """{"type":"hello","speaks":[1]}"""

    private val leaves: List<(ScriptedPage) -> Unit> =
        listOf({ it.stops(1) }, { it.says(hello) }, { it.calls.close() })

    /** A host that answers nothing until it [goesOn]. */
    private class Slow(
        app: Bridged,
    ) {
        val goesOn = CompletableDeferred<Unit>()

        /** What came to its end, by the names of the presses. */
        val ended = mutableListOf<String>()

        init {
            app.link.answers = { request ->
                goesOn.await()
                ended += request.press?.key ?: "read"
                said("\"done\"")
            }
        }
    }

    @Test
    fun `a press ends as it would, though its page stops waiting, begins anew or is gone`() {
        for (leave in leaves) {
            bridged { app ->
                val host = Slow(app)
                val page = app.opens()
                page.presses(1)
                page.reads(2)
                leave(page)
                page.log.clear()
                host.goesOn.complete(Unit)
                passes()
                assertTrue(KEY in host.ended)
                assertEquals("it was made once", 1, app.link.asked.count { it.press == PRESS })
                assertEquals("", page.of(1))
            }
        }
    }

    @Test
    fun `a press that was said right before the page was gone is made too`() =
        bridged { app ->
            val page = app.opens()
            page.calls.hears(
                """{"type":"ask","id":1,"method":"POST","path":"/api/call/session_send",""" +
                    """"headers":{"swarmed-press":"$KEY","swarmed-run":"$RUN"},"pieces":1}""",
            )
            page.calls.hears(ScriptedPage.piece(1, "{}", last = true))
            page.calls.close()
            page.presses(2, press(2))
            assertEquals(listOf(PRESS), app.link.asked.map { it.press })
        }

    @Test
    fun `what only reads ends with whoever waits for it`() {
        for (leave in leaves) {
            bridged { app ->
                val host = Slow(app)
                val page = app.opens()
                page.reads(1)
                leave(page)
                host.goesOn.complete(Unit)
                passes()
                assertEquals(1, app.link.asked.size)
                assertEquals(emptyList<String>(), host.ended)
            }
        }
    }

    @Test
    fun `the next page counts from one again and hears nothing of the last one's presses`() =
        bridged { app ->
            val host = Slow(app)
            val first = app.opens()
            first.presses(1, press(1))
            first.calls.close()
            runCurrent()
            val second = app.opens()
            second.presses(1, press(2))
            second.reads(2)
            assertEquals("", second.of(1))
            host.goesOn.complete(Unit)
            runCurrent()
            assertEquals(listOf(press(1).key, press(2).key, "read"), host.ended)
            assertEquals("200 \"done\"", second.of(1))
            assertEquals("200 \"done\"", second.of(2))
            assertEquals("", first.of(1))
        }

    /** The page takes any answer for a sign that the host is there. */
    @Test
    fun `the page hears that the link is gone before it hears that a press was not sent`() =
        bridged { app ->
            app.link.answers = { AskFailed.NotSent }
            val page = app.opens()
            page.presses(1)
            page.reads(2)
            assertEquals("only a press gets an answer", "failed", page.of(2))
            assertEquals("", page.of(1))
            app.stands.value = Standing.Reaching(null)
            runCurrent()
            assertEquals(
                listOf("failed", "standing", "answer", "piece"),
                page.log.map { it["type"] },
            )
            assertEquals("void", page.pressOf(1))

            page.presses(3)
            assertEquals("it knows already", "void", page.pressOf(3))
        }

    @Test
    fun `a link that is back before anybody was told holds a refusal up for a moment only`() =
        bridged { app ->
            app.link.answers = { AskFailed.NotSent }
            val page = app.opens()
            page.presses(1)
            advanceTimeBy(1.seconds)
            runCurrent()
            assertEquals("void", page.pressOf(1))
        }

    @Test
    fun `only so many calls are under way at once, and the others follow in order`() =
        bridged { app ->
            val host = Slow(app)
            val page = app.opens()
            for (number in 1..30) page.presses(number.toLong(), press(number))
            assertEquals(Room.CALLS, app.link.asked.size)
            host.goesOn.complete(Unit)
            runCurrent()
            assertEquals((1..30).map { press(it).key }, host.ended)
            for (id in 1L..30L) assertEquals("200 \"done\"", page.of(id))
        }

    @Test
    fun `a press that waits too long for its turn is not made, and the page is told so`() =
        bridged { app ->
            val host = Slow(app)
            val page = app.opens()
            for (number in 1..Room.CALLS) page.presses(number.toLong(), press(number))
            page.presses(50, press(50))
            page.reads(51)
            advanceTimeBy(Room.LONGEST_WAIT)
            runCurrent()
            assertEquals("void", page.pressOf(50))
            host.goesOn.complete(Unit)
            passes()
            assertEquals("a read may wait", "200 \"done\"", page.of(51))
            assertTrue(press(50).key !in host.ended)

            page.presses(52, press(52))
            assertEquals("and its place is free again", "200 \"done\"", page.of(52))
        }

    @Test
    fun `questions and the listing do not wait behind calls`() =
        bridged { app ->
            app.link.answers = { request ->
                if (request.press != null) awaitCancellation()
                said("\"here\"")
            }
            val page = app.opens()
            for (number in 1..40) page.presses(number.toLong(), press(number))
            page.asks(100, "/api", "GET")
            page.asks(101, "/api/press", press = PRESS)
            assertEquals("200 \"here\"", page.of(100))
            assertEquals("""200 {"press":"not_done"}""", page.of(101))
        }

    @Test
    fun `an answer too large to be held is told as got, and a read has failed`() =
        bridged { app ->
            val large = ByteArray(Room.MOST_HELD.toInt() / 2 + 1) { 'a'.code.toByte() }
            val answer =
                dev.kauneckas.swarmed.rust
                    .Answer(200, emptyMap(), large)
            app.link.answers = { Asked.Answered(answer) }
            val page = app.opens()
            page.takes = false
            page.reads(1)
            page.presses(2)
            page.reads(3)
            assertEquals("answer_gone", page.pressOf(2))
            assertEquals("failed", page.of(3))
            page.stops(1)
            page.reads(4)
            assertEquals(
                "there is room again",
                Delivery.MOST_UNDER_WAY + 1,
                page.log.count {
                    it.optLong("id") ==
                        4L
                },
            )
        }
}
