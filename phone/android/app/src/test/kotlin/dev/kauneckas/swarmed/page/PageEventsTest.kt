package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Heard
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.asFlow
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
import kotlin.random.Random

/** The host's events on their way to a page. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageEventsTest : StartsPages() {
    /** How many collect the events now, and how many ever did. */
    private var listen = 0
    private var listened = 0
    private var host = Channel<Heard>(Channel.UNLIMITED)

    private fun Bridged.tells() {
        // One for each app, or the one before would go on taking what is said.
        host = Channel(Channel.UNLIMITED)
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
    fun `while the page takes nothing one piece fills up beside those under way, and no more`() =
        bridged { app ->
            var collected = 0
            // As many lines as fit in one piece, to the last letter.
            val line = "a".repeat(PIECE / IN_ONE - 1)
            app.link.tells =
                flow {
                    while (true) {
                        collected++
                        emit(Heard.Line(line))
                    }
                }
            val page = app.opens()
            page.takes = false
            page.listens(3)
            passes()
            // The first goes alone, and after it full pieces.
            assertEquals(1 + Delivery.MOST_UNDER_WAY * IN_ONE, collected)
            assertEquals(Delivery.MOST_UNDER_WAY, page.told("piece").size)
            page.took(3)
            assertEquals(1 + 9 * IN_ONE, collected)
            page.took(3, 3)
            assertEquals(1 + 12 * IN_ONE, collected)
            for (odd in listOf(0L, -1L, Long.MIN_VALUE)) page.took(3, odd)
            assertEquals(1 + 12 * IN_ONE, collected)
            page.took(3, Long.MAX_VALUE / 2048)
            assertEquals("no more than all of them", 1 + 20 * IN_ONE, collected)
            assertTrue(page.told("piece").drop(1).all { it.getString("text").length == PIECE })
            page.reads(4)
            assertEquals("and it holds nothing else up", "200 null", page.of(4))
        }

    @Test
    fun `a thousand lines at once go out in few pieces, in order`() {
        val lines = List(1_000) { """{"hook":$it,"text":"${"é🌹".repeat(it % 90)}"}""" }
        val all = lines.joinToString("") { "$it\n" }
        for (takes in listOf(true, false)) {
            bridged { app ->
                app.tells()
                val page = app.opens()
                page.takes = takes
                page.listens(3)
                says(*lines.toTypedArray())
                runCurrent()
                // One after the other, as from a phone that is slow.
                if (!takes) repeat(20) { page.took(3) }
                assertEquals("200 $all", page.of(3))
                val pieces = page.told("piece").size
                assertTrue("$pieces pieces", pieces <= 2 + all.length / (PIECE - LONGEST_LETTER))
            }
        }
    }

    @Test
    fun `a line that comes alone goes at once, and those after it as soon as it is taken`() =
        bridged { app ->
            app.tells()
            val page = app.opens()
            page.takes = false
            page.listens(3)
            says("1")
            runCurrent()
            assertEquals("200 1\n", page.of(3))
            for (line in 2..4) {
                says("$line")
                runCurrent()
            }
            assertEquals("200 1\n", page.of(3))
            page.took(3)
            val pieces = page.told("piece").map { it.getString("text").lines() }
            assertEquals(listOf(listOf("1", ""), listOf("2", "3", "4", "")), pieces)
            page.took(3)
            says("5")
            runCurrent()
            assertEquals("200 1 2 3 4 5 ", page.of(3).replace('\n', ' '))
        }

    @Test
    fun `lines of any length stay whole however the page takes them`() {
        for (seed in 1..20) {
            val random = Random(seed)
            val lengths = listOf(0, 1, 50, 5_000, PIECE / 3 - 1, PIECE / 3, PIECE)
            val lines = List(60) { "é🌹a–".repeat(lengths.random(random)).drop(random.nextInt(2)) }
            bridged { app ->
                app.tells()
                val page = app.opens()
                page.takes = false
                page.listens(3)
                for (line in lines) {
                    says(line)
                    if (random.nextBoolean()) runCurrent()
                    if (random.nextBoolean()) page.took(3, random.nextLong(1, 4))
                }
                repeat(400) { page.took(3) }
                val pieces = page.told("piece").map { it.getString("text") }
                assertEquals(lines.joinToString("") { "$it\n" }, pieces.joinToString(""))
                assertTrue(pieces.all { it.length in 1..PIECE && !it.last().isHighSurrogate() })
            }
        }
    }

    @Test
    fun `lines that wait still come before the end, however it comes`() {
        for (why in listOf(null, AskFailed.NoAnswer)) {
            bridged { app ->
                app.link.tells = listOfNotNull(Heard.Line("1"), Heard.Line("2"), why).asFlow()
                val page = app.opens()
                page.takes = false
                page.listens(3)
                passes()
                repeat(3) { page.took(3) }
                assertEquals(if (why == null) "200 1\n2\n" else "200 1\n2\nfailed", page.of(3))
                assertTrue(page.isOver(3))
            }
        }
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
        const val IN_ONE = 64

        /** What a piece may have to leave empty at its end, so as not to cut a letter. */
        const val LONGEST_LETTER = 2
    }
}
