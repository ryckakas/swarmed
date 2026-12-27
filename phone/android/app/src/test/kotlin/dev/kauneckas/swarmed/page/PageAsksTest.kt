package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a page's asks lead to, and what it gets for each way they can end. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageAsksTest : StartsPages() {
    private val failures =
        listOf(
            AskFailed.NotSent,
            AskFailed.NoAnswer,
            AskFailed.NotDone,
            AskFailed.AnswerGone,
            AskFailed.NotPaired,
            AskFailed.TooLarge,
            AskFailed.NotUnderstood,
            AskFailed.Refused(503, "Not now."),
            Broke("kept.rs:88"),
        )

    @Test
    fun `each ask is the one request it stands for`() =
        bridged { app ->
            val page = app.opens()
            page.asks(1, "/api", "GET")
            assertEquals(
                Request.What.Listing,
                app.link.asked
                    .single()
                    .what,
            )
            page.asks(2, "/api/call/session_events", body = listOf("""{"text":"é🌹""", """–"}"""))
            val read = app.link.asked.last()
            val call = read.what as Request.What.Call
            assertEquals("session_events", call.command)
            assertArrayEquals("""{"text":"é🌹–"}""".toByteArray(), call.arguments)
            assertEquals(null, read.press)
            page.presses(3)
            assertEquals(
                PRESS,
                app.link.asked
                    .last()
                    .press,
            )
            page.asks(4, "/api/call/session_mark_read")
            assertEquals(4, app.link.asked.size)
            page.asks(5, "/api/press", press = PRESS)
            assertEquals(listOf(PRESS), app.link.askedAfter)
            assertEquals(4, app.link.asked.size)
        }

    @Test
    fun `whatever else a page asks for fails, and nobody hears of it`() =
        bridged { app ->
            val page = app.opens()
            val odd =
                listOf(
                    "POST" to "/api",
                    "get" to "/api",
                    "GET" to "/api/",
                    "GET" to "/api?a",
                    "GET" to "/",
                    "GET" to "",
                    "GET" to "api",
                    "GET" to "/assets/main.js",
                    "GET" to "https://example.org/api",
                    "POST" to "/api/pair",
                    "POST" to "/api/events",
                    "GET" to "/api/press",
                    "POST" to "/api/press",
                    "GET" to "/api/call/session_send",
                    "PUT" to "/api/call/session_send",
                    "POST" to "/api/call/",
                    "POST" to "/api/call/../pair",
                    "POST" to "/api/call/session_send/",
                    "POST" to "/api/call/session_send?a",
                    "POST" to "/api/call/Session",
                    "POST" to "/api/call/${"a".repeat(101)}",
                )
            odd.forEachIndexed { at, (method, path) ->
                page.asks(at + 1L, path, method)
                assertEquals("$method $path", "failed", page.of(at + 1L))
            }
            page.asks(100, "/api", "GET", body = listOf("{}"))
            assertEquals("failed", page.of(100))
            assertEquals(emptyList<Any>(), app.link.asked)
            assertEquals(emptyList<Any>(), app.link.askedAfter)
        }

    /** Without its name it would be done, and the page would ask in vain what came of it. */
    @Test
    fun `a press whose name is broken is never made`() =
        bridged { app ->
            val page = app.opens()
            val broken =
                listOf(
                    Press("short", RUN),
                    Press("k".repeat(65), RUN),
                    Press("k".repeat(15) + " ", RUN),
                    Press("k".repeat(15) + "é", RUN),
                    Press(KEY, ""),
                    Press(KEY, "r".repeat(129)),
                )
            broken.forEachIndexed { at, press ->
                page.presses(at + 1L, press)
                page.asks(at + 101L, "/api/press", press = press)
                assertEquals("failed", page.of(at + 1L))
                assertEquals("failed", page.of(at + 101L))
            }
            for ((id, only) in listOf(50L to "swarmed-press", 51L to "SWARMED-RUN")) {
                page.says(
                    """{"type":"ask","id":$id,"method":"POST","path":"/api/call/a",""" +
                        """"headers":{"$only":"$KEY"},"pieces":0}""",
                )
                assertEquals("failed", page.of(id))
            }
            assertEquals(emptyList<Any>(), app.link.asked)
            assertEquals(emptyList<Any>(), app.link.askedAfter)
        }

    @Test
    fun `an answer comes as the host gave it, a refusal too`() =
        bridged { app ->
            val page = app.opens()
            val headers = mapOf("Content-Type" to "application/json", "X-Other" to "a \"b\"")
            val refusal = """{"error":"é🌹"}"""
            app.link.answers = { Asked.Answered(Answer(422, headers, refusal.toByteArray())) }
            for ((id, asks) in listOf<Pair<Long, (Long) -> Unit>>(
                1L to { page.asks(it, "/api", "GET") },
                2L to { page.reads(it) },
                3L to { page.presses(it) },
            )) {
                asks(id)
                val (head, body) = page.log.filter { it.optLong("id") == id }
                assertEquals(422, head["status"])
                assertEquals(headers, head.getJSONObject("headers").plain())
                assertEquals(refusal, body["text"])
                assertEquals(true, body["last"])
            }
        }

    @Test
    fun `without a press every failure is one`() =
        bridged { app ->
            val page = app.opens()
            failures.forEachIndexed { at, failure ->
                app.link.answers = { failure }
                page.reads(at + 1L)
                page.asks(at + 101L, "/api", "GET")
                assertEquals("$failure", "failed", page.of(at + 1L))
                assertEquals("$failure", "failed", page.of(at + 101L))
            }
        }

    @Test
    fun `a press is told as not done, as got, or not at all, by what is certain`() =
        bridged { app ->
            val page = app.opens()
            // As it is once the link has gone: until then a press waits a moment for that.
            app.stands.value = null
            val expected =
                mapOf(
                    AskFailed.NotSent to "void",
                    AskFailed.NotDone to "void",
                    AskFailed.AnswerGone to "answer_gone",
                    AskFailed.TooLarge to "answer_gone",
                )
            failures.forEachIndexed { at, failure ->
                val id = at + 1L
                app.link.answers = { failure }
                page.presses(id)
                val word = expected[failure]
                if (word == null) {
                    assertEquals("$failure", "failed", page.of(id))
                } else {
                    assertTrue(page.of(id).startsWith("409 "))
                    assertEquals("$failure", word, page.pressOf(id))
                    assertWords(page.of(id).removePrefix("409 "))
                }
            }
            assertEquals("each was asked once", failures.size, app.link.asked.size)
        }

    private fun assertWords(body: String) {
        val error = JSONObject(body).getString("error")
        assertTrue(error, error.length > 20 && error.endsWith("."))
    }

    @Test
    fun `asking after a press comes to what the page makes of the host's own words`() =
        bridged { app ->
            val page = app.opens()
            val expected =
                listOf(
                    CameOf.Done(json(200, "null")) to
                        """200 {"press":"done","status":200,"answer":null}""",
                    CameOf.Done(json(422, """{"error":"No 🌹."}""")) to
                        """200 {"press":"done","status":422,"answer":{"error":"No 🌹."}}""",
                    CameOf.NotDone to """200 {"press":"not_done"}""",
                    CameOf.AnswerGone to """200 {"press":"answer_gone"}""",
                    CameOf.TooLarge to """200 {"press":"answer_gone"}""",
                    CameOf.AnotherRun to """200 {"press":"another_run"}""",
                    CameOf.Refused(503, "Not now.") to """503 {"error":"Not now."}""",
                    CameOf.Refused(400, "No press.") to """400 {"error":"No press."}""",
                    CameOf.NotSent to "failed",
                    CameOf.NoAnswer to "failed",
                    CameOf.NotPaired to "failed",
                    Broke("kept.rs:88") to "failed",
                )
            expected.forEachIndexed { at, (came, told) ->
                app.link.comesOf = { came }
                page.asks(at + 1L, "/api/press", press = PRESS)
                assertEquals(told, page.of(at + 1L))
            }
            app.link.comesOf = { CameOf.NotUnderstood }
            page.asks(100, "/api/press", press = PRESS)
            assertTrue(page.of(100).startsWith("502 {\"error\":"))
            assertFalse(JSONObject(page.of(100).drop(4)).has("press"))
            assertEquals(emptyList<Any>(), app.link.asked)
        }

    @Test
    fun `an answer of several megabytes arrives whole, a piece at a time`() =
        bridged { app ->
            val text = "\"${"é–🌹a".repeat(400_000)}\""
            app.link.answers = { said(text) }
            val page = app.opens()
            page.reads(1)
            assertEquals("200 $text", page.of(1))
            assertTrue(page.told("piece").all { it.getString("text").length <= PIECE })
            assertEquals(1, page.told("piece").count { it.getBoolean("last") })
        }
}
