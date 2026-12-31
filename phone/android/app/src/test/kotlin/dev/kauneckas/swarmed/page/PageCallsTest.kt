package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a page and the app say to each other beside the page's asks. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageCallsTest : StartsPages() {
    private val hello = """{"type":"hello","speaks":[1]}"""
    private val ownScreen = """{"type":"own-screen"}"""
    private val tryAgain = """{"type":"try"}"""

    @Test
    fun `a hello is answered at once, without a link, and how that stands follows`() =
        bridged { app ->
            app.stands.value = null
            app.link.answers = { awaitCancellation() }
            val page = app.loads()
            assertEquals(Talks.NotYet, page.calls.talks.value)
            page.says(hello)
            assertEquals(listOf("hello", "standing"), page.log.map { it["type"] })
            val expected =
                """{"type":"hello","picked":1,"version":"0.1.0","ui":"${one.fingerprint}",""" +
                    """"offers":["drafts","look","notices","own-screen","photos",""" +
                    """"share","views"],""" +
                    """"host":{"name":"Studio","colour":"blue"},"clock":24}"""
            assertEquals(JSONObject(expected).plain(), page.log.first().plain())
            assertFalse(page.log.last().getBoolean("up"))
            assertEquals(Talks.Together, page.calls.talks.value)
        }

    @Test
    fun `each hello says what the phone writes its times in at that moment`() =
        bridged { app ->
            val page = app.loads()
            for (isIn24Hours in listOf(true, false, true)) {
                app.isIn24Hours = isIn24Hours
                page.says(hello)
            }
            assertEquals(listOf(24, 12, 24), page.told("hello").map { it["clock"] })
        }

    @Test
    fun `each field that is announced gets a word of its own, of which the last alone is good`() =
        bridged { app ->
            val page = app.opens()
            page.log.clear()
            repeat(3) { page.says("""{"type":"choosing"}""") }
            val words = page.told("choose").map { it.getString("word") }
            assertEquals("each is answered", 3, words.toSet().size)
            assertEquals("and nothing else is said", 3, page.log.size)
            val good = words.filter { page.calls.word.isIn(listOf(PHOTOS, FieldWord.KIND + it)) }
            assertEquals(listOf(words.last()), good)

            page.says("""{"type":"choosing"}""")
            val left = page.told("choose").last().getString("word")
            page.says(hello)
            assertFalse(page.calls.word.isIn(listOf(PHOTOS, FieldWord.KIND + left)))
        }

    @Test
    fun `without a common number none is named, the page gets nothing more, and a screen knows`() =
        bridged { app ->
            val page = app.loads()
            for ((speaks, older) in listOf("[2,3]" to Side.App, "[]" to Side.Host)) {
                page.log.clear()
                page.says("""{"type":"hello","speaks":$speaks}""")
                val answer = page.log.single()
                assertFalse(answer.has("picked"))
                assertEquals(one.fingerprint, answer["ui"])
                assertEquals(Talks.Apart(older), page.calls.talks.value)
                app.stands.value = Standing.Reaching(null)
                page.asks(1, "/api", "GET")
                page.says("""{"type":"layers","open":1}""")
                page.calls.back()
                runCurrent()
                assertEquals(1, page.log.size)
                assertFalse(page.calls.takesBack.value)
            }
            assertEquals(emptyList<Any>(), app.link.asked)
        }

    @Test
    fun `before its hello a page is told nothing and gets nothing`() =
        bridged { app ->
            val page = app.loads()
            page.asks(1, "/api", "GET")
            page.presses(2)
            page.says("""{"type":"choosing"}""")
            page.says("""{"type":"newer","text":"More"}""")
            page.calls.back()
            app.stands.value = Standing.Reaching(null)
            runCurrent()
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(emptyList<Any>(), app.link.asked)
            assertEquals(emptyList<String>(), page.calls.newer.value)
        }

    @Test
    fun `every way the link can stand is told, and only what changed for the page`() =
        bridged { app ->
            val page = app.opens()

            fun failed(how: Unreached) = Standing.Reaching(ReachFailed.NotReached(how))
            val said =
                listOf(
                    UP.copy(way = Way.Direct) to null,
                    Standing.Reaching(null) to "down",
                    failed(Unreached.Phone) to null,
                    failed(Unreached.NoAnswer) to "silent",
                    failed(Unreached.Silent) to null,
                    failed(Unreached.Refused) to "down",
                    failed(Unreached.NoRelay) to "no-relay",
                    failed(Unreached.RelayRefuses) to "app-too-old",
                    failed(Unreached.Silent) to "silent",
                    Standing.Reaching(ReachFailed.TryAgain) to "down",
                    UP to "up",
                    Standing.Over(ReachFailed.NotPaired) to "stopped",
                    UP to "up",
                    Standing.Over(
                        ReachFailed.VersionsDoNotFit(Side.App, "9.9.9", listOf(3u, 2u)),
                    ) to
                        "stopped",
                    UP to "up",
                    Standing.Stopped to "down",
                    UP to "up",
                    Broke("kept.rs") to "stopped",
                    Standing.Over(ReachFailed.TryAgain) to null,
                    Standing.Reaching(null) to "down",
                    UP to "up",
                    null to "down",
                )
            for ((stands, expected) in said) {
                page.log.clear()
                app.stands.value = stands
                runCurrent()
                val told =
                    page.told("standing").map {
                        if (it.getBoolean("up")) "up" else it.optString("cause").ifEmpty { "down" }
                    }
                assertEquals("$stands", listOfNotNull(expected), told)
            }
        }

    @Test
    fun `offline is told as Android says so, whatever the link still says`() =
        bridged { app ->
            val page = app.opens()

            fun causes() =
                page.told("standing").map { "${it["up"]} ${it.optString("cause")}" }.also {
                    page.log.clear()
                }
            app.network.value = Network.None
            runCurrent()
            assertEquals("before any try failed", listOf("false offline"), causes())
            for (stands in listOf(Standing.Reaching(null), Standing.Stopped, UP)) {
                app.stands.value = stands
                runCurrent()
                assertEquals("$stands", emptyList<String>(), causes())
            }
            app.stands.value = Standing.Reaching(null)
            app.network.value = Network.There(2)
            runCurrent()
            assertEquals("a link that is only made has no cause", listOf("false "), causes())
        }

    @Test
    fun `a page that opens offline hears it with the answer to its hello`() =
        bridged { app ->
            app.stands.value = Standing.Reaching(null)
            app.network.value = Network.None
            val page = app.loads()
            page.says(hello)
            assertEquals("offline", page.told("standing").single()["cause"])
        }

    @Test
    fun `a page gets the app's own screen after its hello, each time that it asks`() =
        bridged { app ->
            val page = app.loads()
            page.says(ownScreen)
            assertEquals(0, app.left)
            page.says(hello)
            page.log.clear()
            for (times in 1..2) {
                page.says(ownScreen)
                assertEquals(times, app.left)
            }
            assertEquals("it is no ask, so it has no answer", emptyList<Any>(), page.log)
        }

    @Test
    fun `a press on Try again on a page is the app's to make, after its hello, and no ask`() =
        bridged { app ->
            val page = app.loads()
            page.says(tryAgain)
            assertEquals(0, app.tried)
            page.says(hello)
            page.log.clear()
            for (times in 1..2) {
                page.says(tryAgain)
                assertEquals(times, app.tried)
            }
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(emptyList<Any>(), app.link.asked)
        }

    @Test
    fun `a page is told once which session to open, and only the last that the user pressed`() =
        bridged { app ->
            app.notices.opens(9)
            app.notices.opens(12)
            val page = app.loads()
            assertEquals("not before its hello", emptyList<Any>(), page.log)
            page.says(hello)
            assertEquals(listOf("hello", "standing", "open"), page.log.map { it["type"] })
            assertEquals(12, page.log.last()["session"])
            page.log.clear()
            page.says(hello)
            assertEquals("a new page", emptyList<Any>(), page.told("open"))
            repeat(2) {
                app.notices.opens(12)
                runCurrent()
            }
            assertEquals("each press is another", 2, page.told("open").size)
        }

    @Test
    fun `a page without a common number is told of no session, and the next one is`() =
        bridged { app ->
            val page = app.loads()
            page.says("""{"type":"hello","speaks":[2]}""")
            app.notices.opens(12)
            runCurrent()
            assertEquals(emptyList<Any>(), page.told("open"))
            page.says(hello)
            assertEquals(12, page.told("open").single()["session"])
        }

    @Test
    fun `a page says which sessions wait after its hello, each time that it does`() =
        bridged { app ->
            val page = app.loads()
            val waiting = """{"type":"waiting","sessions":[12,15]}"""
            page.says(waiting)
            assertEquals(emptyList<Any>(), app.waiting)
            page.says(hello)
            page.log.clear()
            repeat(2) { page.says(waiting) }
            page.says("""{"type":"waiting","sessions":[]}""")
            assertEquals(listOf(setOf(12L, 15L), setOf(12L, 15L), emptySet()), app.waiting)
            assertEquals("it is no ask", emptyList<Any>(), page.log)
        }

    @Test
    fun `another link to the same host is told and asked over, and the page stays`() =
        bridged { app ->
            val page = app.opens()
            app.stands.value = Standing.Stopped
            runCurrent()
            page.log.clear()
            val next = ScriptedLink().apply { answers = { said("\"next\"") } }
            app.shown.value = Shown.OnHost(Bridged.host("Studio"), MutableStateFlow(UP), next)
            runCurrent()
            assertTrue(page.told("standing").single().getBoolean("up"))
            page.reads(1)
            assertEquals("200 \"next\"", page.of(1))
            assertEquals(emptyList<Any>(), app.link.asked)
        }

    @Test
    fun `a newer UI is told once it is whole, also to a page that comes to it late`() =
        started { files ->
            val host = ScriptedUiHost(one)
            files.follows(host)
            host.comes()
            runCurrent()
            val app = Bridged(this, files.opens(), files.ui)
            val page = app.opens()
            host.instead = { awaitCancellation() }
            host.comes(two)
            runCurrent()
            assertEquals(emptyList<Any>(), page.log)
            host.instead = { null }
            host.goes()
            runCurrent()
            host.comes(two)
            passes()
            assertEquals(two.fingerprint, page.told("ui").single()["fingerprint"])

            page.log.clear()
            page.says(hello)
            assertEquals(listOf("hello", "standing", "ui"), page.log.map { it["type"] })
            assertEquals(one.fingerprint, page.log.first()["ui"])
        }

    @Test
    fun `the screens know whose Back is and what is newer, and Back goes to the page`() =
        bridged { app ->
            val page = app.opens()
            assertFalse(page.calls.takesBack.value)
            page.says("""{"type":"layers","open":1e15}""")
            assertTrue(page.calls.takesBack.value)
            page.calls.back()
            runCurrent()
            assertEquals("back", page.log.single()["type"])
            page.says("""{"type":"newer","text":"Photos\nViews\u0007"}""")
            assertEquals(listOf("Photos", "Views"), page.calls.newer.value)

            page.says("""{"type":"layers","open":2}""")
            page.says(hello)
            assertFalse(page.calls.takesBack.value)
            assertEquals(emptyList<String>(), page.calls.newer.value)
        }

    @Test
    fun `a look is in the first word to the next page of the same host, and to no other host's`() =
        started { files ->
            val host = ScriptedUiHost(one)
            files.follows(host)
            host.comes()
            runCurrent()
            val app = Bridged(this, files.opens(), files.ui)
            val page = app.opens()
            page.says("""{"type":"look","text":"$LOOK","background":"#1a1420"}""")
            assertEquals("it is answered with nothing", emptyList<Any>(), page.log)
            page.says("""{"type":"look","text":"$LOOK, too","background":"red"}""")
            for (next in listOf(page, app.loads())) {
                next.says(hello)
                val given = next.told("hello").single().getJSONObject("look")
                assertEquals(mapOf("text" to "$LOOK, too"), given.plain())
            }

            val other = files.files.of(MadeUpFiles.host(HostId(ByteArray(32) { 9 })))
            val others = Bridged(this, files.opens(), other).loads()
            others.says(hello)
            assertFalse(others.log.first().has("look"))
        }

    @Test
    fun `a look that is said before the hello, or by a page that is gone, is not kept`() =
        started { files ->
            val host = ScriptedUiHost(one)
            files.follows(host)
            host.comes()
            runCurrent()
            val app = Bridged(this, files.opens(), files.ui)
            val look = """{"type":"look","text":"$LOOK"}"""
            app.loads().says(look)
            app.opens().apply { calls.close() }.says(look)
            assertNull(files.ui.look.now.value)
        }

    @Test
    fun `what is typed is in the first word to the next page of the same host, and no other's`() =
        started { files ->
            val app = bridges(files)
            val page = app.opens()
            page.says(ScriptedPage.DRAFTS)
            page.types("1/message/12", LOOK)
            page.types("1/message/13", "Please")
            page.types("1/message/13", null)
            assertEquals("it is answered with nothing", emptyList<Any>(), page.log)
            val next = app.loads()
            next.says(hello)
            val given = next.told("hello").single().getJSONArray("drafts")
            assertEquals(listOf(mapOf("place" to "1/message/12", "text" to LOOK)), given.plain())
            page.types("1/message/12", "Late")
            assertEquals("only the last page says", LOOK, files.typed["1/message/12"])

            val other = files.files.of(MadeUpFiles.host(HostId(ByteArray(32) { 9 })))
            val others = Bridged(this, files.opens(), other).loads()
            others.says(hello)
            assertFalse(others.log.first().has("drafts"))
        }

    @Test
    fun `a page that cannot go on by the hello is given nothing of it, and it stays`() =
        started { files ->
            val app = bridges(files)
            app.opens().types("1/message/12", "Please")
            val page = app.loads()
            page.says("""{"type":"hello","speaks":[2]}""")
            assertFalse(page.log.single().has("drafts"))
            page.types("1/message/12", null)
            assertEquals(mapOf("1/message/12" to "Please"), files.typed)
            page.says(hello)
            assertTrue(page.told("hello").last().has("drafts"))
        }

    @Test
    fun `a page has the app take care of what is typed only once it has said so`() =
        started { files ->
            val app = bridges(files)
            val drafts = files.ui.drafts
            app.loads().says(ScriptedPage.DRAFTS)
            assertFalse("before its hello", drafts.isInHand)
            val page = app.opens()
            assertFalse(drafts.isInHand)
            page.says(ScriptedPage.DRAFTS)
            assertTrue(drafts.isInHand)
            page.calls.close()
            runCurrent()
            assertTrue("what it said stays", drafts.isInHand)
            app.opens()
            assertFalse("the next one has yet to", drafts.isInHand)
        }

    /** A layer may stay as it is asked to close, and then as many are open as before. */
    @Test
    fun `Back is the page's again once it has answered, however many layers it says are open`() =
        bridged { app ->
            val page = app.opens()
            val layers = { open: Int -> page.says("""{"type":"layers","open":$open}""") }
            layers(2)
            for (left in listOf(1, 1)) {
                page.calls.back()
                assertFalse(page.calls.takesBack.value)
                runCurrent()
                assertFalse(page.calls.takesBack.value)
                layers(left)
                assertTrue(page.calls.takesBack.value)
            }
            page.calls.back()
            layers(0)
            assertFalse(page.calls.takesBack.value)
        }

    @Test
    fun `a page that is gone is told nothing more`() =
        bridged { app ->
            val page = app.opens()
            page.says("""{"type":"layers","open":2}""")
            page.calls.close()
            runCurrent()
            app.stands.value = Standing.Reaching(null)
            page.reads(1)
            page.says(hello)
            page.calls.back()
            runCurrent()
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(emptyList<Any>(), app.link.asked)
            assertFalse(page.calls.takesBack.value)
        }

    @Test
    fun `a second hello in the middle ends what the page read, and tells it nothing`() =
        bridged { app ->
            val page = app.opens()
            page.takes = false
            app.link.tells = kotlinx.coroutines.flow.flow { awaitCancellation() }
            page.listens(1)
            app.link.answers = { said("\"${"a".repeat(PIECE * 20)}\"") }
            page.reads(2)
            app.link.answers = { awaitCancellation() }
            page.reads(3)
            page.says(
                """{"type":"ask","id":4,"method":"POST","path":"/api/call/a","headers":{},""" +
                    """"pieces":2}""",
            )
            page.log.clear()
            page.says(hello)
            assertEquals(listOf("hello", "standing"), page.log.map { it["type"] })
            page.log.clear()
            page.takes = true
            page.took(2, 20)
            page.says(ScriptedPage.piece(4, "{}", last = true))
            page.stops(3)
            passes()
            assertEquals(emptyList<Any>(), page.log)

            app.link.answers = { said("\"new\"") }
            for (id in 1L..4L) page.reads(id)
            for (id in 1L..4L) assertEquals("200 \"new\"", page.of(id))
        }

    @Test
    fun `nothing is posted by two at once, and in the order it was said`() =
        bridged { app ->
            val page = app.opens()
            launch { app.stands.value = Standing.Reaching(null) }
            for (id in 1L..20L) page.reads(id)
            for (id in 1L..20L) {
                val types = page.log.filter { it.optLong("id") == id }.map { it["type"] }
                assertEquals(listOf("answer", "piece"), types)
            }
        }

    private companion object {
        /** The app never reads one, so any text is as good. */
        const val LOOK = "dark, with roses"
    }
}
