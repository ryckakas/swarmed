package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog

/** What a page that is broken, or means harm, comes to. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageLimitsTest : StartsPages() {
    private val hello = """{"type":"hello","speaks":[1]}"""

    private fun ask(
        id: Long,
        pieces: Int,
        press: Boolean = false,
    ): String {
        val headers = if (press) """"swarmed-press":"$KEY","swarmed-run":"$RUN"""" else ""
        return """{"type":"ask","id":$id,"method":"POST","path":"/api/call/a",""" +
            """"headers":{$headers},"pieces":$pieces}"""
    }

    @Test
    fun `of a thousand asks at once those beyond the limit are not done, and the others are`() =
        bridged { app ->
            val goesOn = CompletableDeferred<Unit>()
            app.link.answers = {
                goesOn.await()
                said("1")
            }
            app.link.comesOf = {
                goesOn.await()
                CameOf.NotDone
            }
            val page = app.opens()
            for (id in 1L..1_000L) {
                when (id % 3) {
                    0L -> page.presses(id, press(id))
                    1L -> page.asks(id, "/api/press", press = PRESS)
                    else -> page.reads(id)
                }
            }
            for (id in 1L..256L) assertEquals("", page.of(id))
            for (id in 257L..1_000L) {
                // Asking after a press names one too, and is not to be told as a press not done.
                if (id % 3 ==
                    0L
                ) {
                    assertEquals("void", page.pressOf(id))
                } else {
                    assertEquals("failed", page.of(id))
                }
            }
            goesOn.complete(Unit)
            passes()
            for (id in 1L..256L) assertTrue("$id", page.isOver(id))
            val presses = app.link.asked.mapNotNull { it.press }
            assertEquals("no press was made twice", presses.toSet().size, presses.size)
            page.reads(2_000)
            assertEquals("200 1", page.of(2_000))
        }

    @Test
    fun `presses of pages that are gone count too`() =
        bridged { app ->
            app.link.answers = { kotlinx.coroutines.awaitCancellation() }
            val page = app.opens()
            for (id in 1L..256L) page.presses(id, press(id))
            page.says(hello)
            page.log.clear()
            page.reads(1)
            assertEquals("failed", page.of(1))
            passes()
            page.reads(2)
            assertEquals("those that got no turn are over by now", "", page.of(2))
        }

    @Test
    fun `a body has a largest size, and all of them together`() =
        bridged { app ->
            val page = app.opens()
            val piece = "é".repeat(262_144)
            val most = List(16) { piece }
            page.asks(1, "/api/call/a", body = most)
            val call =
                app.link.asked
                    .single()
                    .what as Request.What.Call
            assertEquals(Body.LARGEST, call.arguments.size)
            assertEquals("200 null", page.of(1))

            page.asks(2, "/api/call/a", body = most + "a")
            assertEquals("failed", page.of(2))
            page.asks(3, "/api/call/a", press = PRESS, body = most + "a")
            assertEquals("void", page.pressOf(3))
            assertEquals(1, app.link.asked.size)

            // Eight that never come to their end fill all the room there is.
            for (id in 10L..17L) {
                page.says(ask(id, pieces = 17))
                for (text in most) page.says(ScriptedPage.piece(id, text, last = false))
            }
            page.presses(20)
            assertEquals("void", page.pressOf(20))
            page.stops(10)
            page.presses(21)
            assertEquals("200 null", page.of(21))
            page.says(hello)
            page.asks(1, "/api/call/a", body = most)
            assertEquals(3, app.link.asked.size)
        }

    @Test
    fun `a body whose pieces do not add up is not sent`() =
        bridged { app ->
            val page = app.opens()
            page.says(ask(1, pieces = 2, press = true))
            page.says(ScriptedPage.piece(1, "{}", last = true))
            assertEquals("failed", page.of(1))
            page.says(ask(2, pieces = 1))
            page.says(ScriptedPage.piece(2, "{}", last = false))
            assertEquals("failed", page.of(2))
            page.says(ask(3, pieces = 2))
            page.says("""{"type":"piece","id":3,"text":7}""")
            page.says(ScriptedPage.piece(3, "{}", last = true))
            assertEquals("failed", page.of(3))
            page.says("""{"type":"ask","id":4}""")
            assertEquals("failed", page.of(4))
            assertEquals(emptyList<Any>(), app.link.asked)
        }

    @Test
    fun `what is said of an ask that is over, or never was, is passed over`() =
        bridged { app ->
            val page = app.opens()
            page.reads(1)
            page.log.clear()
            for (id in listOf(1L, 77L)) {
                page.says(ScriptedPage.piece(id, "{}", last = true))
                page.says("""{"type":"piece","id":$id}""")
                page.took(id, 9)
                page.stops(id)
            }
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(1, app.link.asked.size)
        }

    @Test
    fun `of two asks with one number neither gets an answer, and a number with a gap is as good`() =
        bridged { app ->
            val goesOn = CompletableDeferred<Unit>()
            app.link.answers = {
                goesOn.await()
                said("1")
            }
            val page = app.opens()
            page.presses(9)
            page.presses(9, Press("another-press-by-name", RUN))
            assertEquals("failed", page.of(9))
            // Its body would be one of two halves.
            page.says(ask(12, pieces = 2))
            page.says(ScriptedPage.piece(12, "{", last = false))
            page.says(ask(12, pieces = 2))
            page.says(ScriptedPage.piece(12, "}", last = true))
            assertEquals("failed", page.of(12))
            goesOn.complete(Unit)
            passes()
            assertEquals("failed", page.of(9))
            assertEquals(listOf(PRESS), app.link.asked.map { it.press })
            page.log.clear()
            page.reads(9)
            assertEquals("a number that is over is free", "200 1", page.of(9))
        }

    @Test
    fun `more than can be read is passed over, and the app goes on`() =
        bridged { app ->
            val page = app.opens()
            page.says("a".repeat(LONGEST_MESSAGE * 2))
            page.says("[".repeat(100_000))
            page.says("""{"type":"ask","id":1,"headers":${"{\"a\":".repeat(100_000)}""")
            // Nothing is read in between, since the test does not let the app run.
            val layers = """{"type":"layers","open":1,"more":"${"a".repeat(1_000_000)}"}"""
            repeat(100) { page.calls.hears(layers) }
            page.calls.hears("""{"type":"layers","open":2}""")
            runCurrent()
            assertTrue(page.calls.layers.value > 0)
            page.says("""{"type":"layers","open":3}""")
            assertEquals(3, page.calls.layers.value)
            page.reads(5)
            assertEquals("200 null", page.of(5))
        }

    /** Its words may be anything of the user's, and other programs may read a log. */
    @Test
    fun `nothing of what goes back and forth is in the log or in a text`() =
        bridged { app ->
            ShadowLog.clear()
            val secret = "water-the-roses"
            app.shown.value =
                dev.kauneckas.swarmed.hosts.Shown.OnHost(
                    Bridged.host(secret),
                    app.stands,
                    app.link,
                )
            val page = app.opens()
            app.link.tells = flowOf(Heard.Line("\"$secret\""))
            page.listens(1)
            page.presses(2, body = "\"$secret\"")
            app.link.answers = { said("\"$secret\"") }
            page.reads(3)
            app.link.answers = {
                Asked.Answered(Answer(200, mapOf(secret to secret), "\"$secret\"".toByteArray()))
            }
            page.reads(4)
            page.asks(5, "/$secret", "GET")
            for (broken in listOf(
                """{"$secret":""",
                """{"type":"ask","id":6,"path":"$secret"}""",
            )) {
                page.says(broken)
                assertFalse(secret in "${readPage(broken)}")
            }
            page.says("""{"type":"newer","text":"$secret"}""")
            for (said in listOf(ask(7, 1), hello, ScriptedPage.piece(7, secret, last = true))) {
                assertFalse(secret in "${readPage(said)}")
            }
            assertFalse(secret in "${page.calls} ${app.shown.value}")
            assertEquals(emptyList<Any>(), ShadowLog.getLogs().filter { secret in "$it" })
            assertEquals(emptyList<Any>(), ShadowLog.getLogs().filter { it.tag == "Swarmed" })
        }
}
