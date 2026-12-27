package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Heard
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.test.runCurrent
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The host's events on their way to a page. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageEventsTest : StartsPages() {
    /** How many collect the events now, and how many ever did. */
    private var listen = 0
    private var listened = 0
    private val host = Channel<Heard>(Channel.UNLIMITED)

    private fun Bridged.tells() {
        link.tells =
            host
                .receiveAsFlow()
                .onStart {
                    listen++
                    listened++
                }.onCompletion { listen-- }
    }

    private fun says(vararg lines: String) =
        lines.forEach { host.trySend(Heard.Line(it)).getOrThrow() }

    @Test
    fun `the answer begins with the first thing the host says, and each line ends as one`() =
        bridged { app ->
            app.tells()
            val page = app.opens()
            page.listens(3)
            assertEquals(emptyList<Any>(), page.log)
            says(PING)
            runCurrent()
            assertEquals("200 $PING\n", page.of(3))
            val headers = page.log.first().getJSONObject("headers")
            assertEquals("application/x-ndjson", headers["Content-Type"])
            val (hook, lagged) = """{"hook":"é🌹"}""" to """{"lagged":true}"""
            says(hook, lagged)
            runCurrent()
            assertEquals(listOf("200 $PING", hook, lagged, ""), page.of(3).split('\n'))
            assertFalse(page.isOver(3))
        }

    @Test
    fun `a line of megabytes comes in pieces that end at letters`() =
        bridged { app ->
            app.tells()
            val page = app.opens()
            page.listens(3)
            val line = """{"hook":"${"é–🌹a".repeat(400_000)}"}"""
            says(line)
            runCurrent()
            assertEquals("200 $line\n", page.of(3))
            for (piece in page.told("piece")) {
                val text = piece.getString("text")
                assertTrue(text.length <= PIECE && !text.last().isHighSurrogate())
            }
        }

    @Test
    fun `while the page takes nothing no more is collected than may be under way`() =
        bridged { app ->
            var collected = 0
            app.link.tells =
                flow {
                    while (true) {
                        collected++
                        emit(Heard.Line("{\"ping\":$collected}"))
                    }
                }
            val page = app.opens()
            page.takes = false
            page.listens(3)
            passes()
            assertEquals(Delivery.MOST_UNDER_WAY, collected)
            assertEquals(Delivery.MOST_UNDER_WAY, page.told("piece").size)
            page.took(3)
            assertEquals(Delivery.MOST_UNDER_WAY + 1, collected)
            page.took(3, 3)
            assertEquals(Delivery.MOST_UNDER_WAY + 4, collected)
            for (odd in listOf(0L, -1L, Long.MIN_VALUE)) page.took(3, odd)
            assertEquals(Delivery.MOST_UNDER_WAY + 4, collected)
            page.took(3, Long.MAX_VALUE / 2048)
            assertEquals("no more than all of them", 2 * Delivery.MOST_UNDER_WAY + 4, collected)
            page.reads(4)
            assertEquals("and it holds nothing else up", "200 null", page.of(4))
        }

    @Test
    fun `an answer that nobody takes stops too, and goes on when somebody does`() =
        bridged { app ->
            val text = "\"${"a".repeat(PIECE * 20)}\""
            app.link.answers = { said(text) }
            val page = app.opens()
            page.takes = false
            page.reads(1)
            passes()
            assertEquals(Delivery.MOST_UNDER_WAY, page.told("piece").size)
            page.takes = true
            page.took(1, 8)
            assertEquals("200 $text", page.of(1))
        }

    @Test
    fun `events that end say so`() {
        val line = Heard.Line(PING)
        val cases =
            listOf(
                flowOf(line) to "200 $PING\n",
                flowOf(line, AskFailed.NoAnswer) to "200 $PING\nfailed",
                flowOf(line, AskFailed.Refused(503, "No.")) to "200 $PING\nfailed",
                flowOf(AskFailed.NoAnswer) to "failed",
                flowOf(AskFailed.NotSent) to "failed",
                flowOf(AskFailed.NotPaired) to "failed",
                flowOf(Broke("Kept.events")) to "failed",
                flowOf(AskFailed.Refused(503, "Not now.")) to """503 {"error":"Not now."}""",
                flowOf<Heard>() to "failed",
            )
        for ((tells, told) in cases) {
            bridged { app ->
                app.link.tells = tells
                val page = app.opens()
                page.listens(3)
                assertEquals(told, page.of(3))
                assertTrue(page.isOver(3))
                app.link.tells = flowOf(line)
                page.listens(4)
                assertEquals("200 $PING\n", page.of(4))
            }
        }
    }

    @Test
    fun `there is one listener, the last that asked`() =
        bridged { app ->
            app.tells()
            val page = app.opens()
            page.listens(1)
            says("1")
            runCurrent()
            page.listens(2)
            assertEquals("200 1\nfailed", page.of(1))
            assertEquals(1 to 2, listen to listened)
            page.stops(2)
            assertEquals(0, listen)
            page.listens(5)
            assertEquals(1 to 3, listen to listened)
            page.says("""{"type":"hello","speaks":[1]}""")
            assertEquals(0, listen)
            page.log.clear()
            page.listens(1)
            page.calls.close()
            val next = app.opens()
            assertEquals(0, listen)
            next.listens(1)
            says("2")
            runCurrent()
            assertEquals("200 2\n", next.of(1))
            assertEquals("", page.of(1))
            assertEquals(1, listen)
        }

    @Test
    fun `the events get through beside an answer that takes long`() =
        bridged { app ->
            app.tells()
            app.link.answers = { said("\"${"a".repeat(PIECE * 40)}\"") }
            val page = app.opens()
            page.listens(1)
            page.takes = false
            page.reads(2)
            says("1")
            runCurrent()
            assertEquals("200 1\n", page.of(1))
            assertFalse(page.isOver(2))
        }

    @Test
    fun `a page that stops waiting before the link is there listens no more`() =
        bridged { app ->
            app.link.tells = flow { awaitCancellation() }
            val page = app.opens()
            page.listens(1)
            page.stops(1)
            app.link.tells = flowOf(Heard.Line("2"))
            page.listens(2)
            assertEquals("200 2\n", page.of(2))
            assertEquals(emptyList<JSONObject>(), page.log.filter { it.optLong("id") == 1L })
        }

    private companion object {
        const val PING = """{"ping":1}"""
    }
}
