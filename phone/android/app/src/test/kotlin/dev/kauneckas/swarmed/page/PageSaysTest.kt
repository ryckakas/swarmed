package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Side
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What is made of messages that no page of ours says. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageSaysTest {
    @Test
    fun `what is no message is passed over`() {
        val none =
            listOf(
                "",
                " ",
                "null",
                "7",
                "\"hello\"",
                "[]",
                "{}",
                "{",
                "}",
                """{"type":"hello"}""",
                """{"type":"hello","speaks":1}""",
                """{"type":"hello","speaks":[1]""",
                """{"type":"hello","speaks":[1]} {}""",
                """{"type":"hello","speaks":[1]}x""",
                """{type:"hello","speaks":[1]}""",
                """{"type":["hello"],"speaks":[1]}""",
                """{"type":"sing","id":1}""",
                """{"type":"layers"}""",
                """{"type":"layers","open":-1}""",
                """{"type":"layers","open":"2"}""",
                """{"type":"newer","text":7}""",
                """{"type":"look"}""",
                """{"type":"look","background":"#1a1420"}""",
                """{"type":"look","text":{"theme":"dark"}}""",
                """{"type":"draft"}""",
                """{"type":"draft","text":"a"}""",
                """{"type":"draft","place":12,"text":"a"}""",
                """{"type":"draft","place":["a"],"text":"a"}""",
                """{"type":"took","id":1}""",
                """{"type":"took","id":1,"pieces":0}""",
                """{"type":"took","id":1,"pieces":-9007199254740991}""",
                """{"type":"took","id":1,"pieces":1.5}""",
                """{"type":"stop"}""",
                """{"type":"newer","text":"\u12"}""",
                """{"type":"newer","text":"\uzzzz"}""",
                "\u0000",
                "🌹",
            )
        for (text in none) assertNull(text, readPage(text))
    }

    @Test
    fun `an ask without a number is passed over, and one with a broken rest is known by it`() {
        val rest = """"method":"GET","path":"/api","headers":{},"pieces":0"""
        for (id in listOf("0", "-1", "1.5", "\"1\"", "null", "[1]", "9007199254740993", "1e400")) {
            assertNull(id, readPage("""{"type":"ask","id":$id,$rest}"""))
        }
        val most = readPage("""{"type":"ask","id":9007199254740991,$rest}""") as PageSays.Ask
        assertEquals(9_007_199_254_740_991, most.id)
        assertEquals(1L, (readPage("""{"type":"ask","id":1.0,$rest}""") as PageSays.Ask).id)

        for (broken in listOf(
            "",
            ""","method":"GET","path":"/api","headers":{}""",
            ""","method":"GET","path":"/api","headers":{},"pieces":-1""",
            ""","method":"GET","path":"/api","headers":[],"pieces":0""",
            ""","method":"GET","path":"/api","headers":{"a":1},"pieces":0""",
            ""","method":"GET","path":["/api"],"headers":{},"pieces":0""",
        )) {
            val read = readPage("""{"type":"ask","id":5$broken}""")
            assertTrue(broken, read is PageSays.BrokenAsk && read.id == 5L)
        }
        for (broken in listOf("", ""","text":"a"""", ""","text":"a","last":"true"""")) {
            val read = readPage("""{"type":"piece","id":5$broken}""")
            assertTrue(broken, read is PageSays.BrokenPiece && read.id == 5L)
        }
    }

    @Test
    fun `the order, what is unknown and the size of a header's letters do not count`() {
        val ask =
            readPage(
                """{"pieces":2,"new":{"id":[9,{"type":"stop"}]},"headers":{"Swarmed-RUN":"r"},""" +
                    """"path":"/api","method":"GET","id":7,"type":"ask","more":null}""",
            ) as PageSays.Ask
        assertEquals(7L, ask.id)
        assertEquals(mapOf("swarmed-run" to "r"), ask.headers)
        val hello = readPage("""{"type":"hello","speaks":[3,"2",[1],1,2.5,null]}""")
        assertEquals(listOf(3L, 1L), (hello as PageSays.Hello).speaks)
    }

    @Test
    fun `no nesting is too deep, wherever it is`() {
        for (deep in listOf(100_000, LONGEST_MESSAGE / 2 - 100)) {
            for ((opens, closes) in listOf("[" to "]", """{"a":""" to "}")) {
                val levels = deep / opens.length
                val nested = opens.repeat(levels) + "1" + closes.repeat(levels)
                for (field in listOf("new", "speaks", "headers", "type", "id")) {
                    val text = """{"$field":$nested,"type":"layers","open":1}"""
                    assertTrue(field, readPage(text) is PageSays.Layers)
                }
                assertNull(readPage(nested))
                assertNull(readPage("""{"type":"layers","open":1,"new":${opens.repeat(levels)}"""))
                val within =
                    """{"type":"layers","open":1,"headers":{"a":$nested},"speaks":[$nested]}"""
                if (within.length <= LONGEST_MESSAGE) assertNotNull(readPage(within))
            }
        }
    }

    @Test
    fun `a message has a largest size`() {
        val frame = """{"type":"newer","text":""}""".length

        fun newer(length: Int) = """{"type":"newer","text":"${"a".repeat(length - frame)}"}"""
        assertNotNull(readPage(newer(1_048_576)))
        assertNull(readPage(newer(1_048_577)))
    }

    @Test
    fun `a look has a largest size, and one that is longer is none rather than cut`() {
        fun look(length: Int) =
            readPage("""{"type":"look","text":"${"\\\"".repeat(length)}","background":"#1a1420"}""")
        val longest = look(262_144) as PageSays.Look
        assertEquals("\"".repeat(262_144), longest.look.text)
        assertEquals("#1a1420", longest.look.background)
        assertNull(look(262_145))
    }

    @Test
    fun `what was typed is read as it is, and nothing but a text is one`() {
        val text = """🌹 "\ </script>""" + "\u0000\n"
        for (said in listOf("", text, "a".repeat(262_145))) {
            val draft = readPage(ScriptedPage.draft(said, said)) as PageSays.Draft
            assertEquals(said, draft.place)
            assertEquals(said, draft.text)
        }
        for (none in listOf("null", "7", "true", """["a"]""", """{"text":"a"}""")) {
            val said = readPage("""{"type":"draft","place":"a","text":$none}""") as PageSays.Draft
            assertNull("nothing older may stay there", said.text)
        }
        assertSame(PageSays.Drafts, readPage("""{"type":"drafts","text":1}"""))
    }

    @Test
    fun `a background is six figures of a colour or none, and the look is read all the same`() {
        fun background(said: String): String? {
            val look = readPage("""{"type":"look","text":"a","background":$said}""")
            assertEquals(said, "a", (look as PageSays.Look).look.text)
            return look.look.background
        }
        assertEquals("#1a1420", background(""""#1a1420""""))
        assertEquals("#FFFFFF", background(""""#FFFFFF""""))
        for (none in listOf("null", "7", """["#1a1420"]""", """{"a":"#1a1420"}""")) {
            assertNull(none, background(none))
        }
        val texts =
            listOf(
                "",
                "red",
                "#fff",
                "#1a1420ff",
                "#1a142g",
                " #1a1420",
                "#1a1420\n",
                "rgb(1, 2, 3)",
            )
        for (none in texts) assertNull(none, background(JSONObject.quote(none)))
    }

    @Test
    fun `nothing of a look is in what it is called as a string`() {
        val said = readPage("""{"type":"look","text":"roses","background":"#1a1420"}""")
        val look = (said as PageSays.Look).look
        for (text in listOf("$said", "$look")) {
            assertFalse(text, "roses" in text || "1a1420" in text)
        }
    }

    @Test
    fun `the numbers of both sides come to the newest they share, or to which one is older`() {
        assertEquals(1L, picked(listOf(3, 1, 2)))
        assertNull(picked(listOf(2, 3)))
        assertNull(picked(emptyList()))
        assertEquals(Side.App, older(listOf(3, 2)))
        assertEquals(Side.Host, older(listOf(0)))
        assertEquals(Side.Host, older(emptyList()))
    }

    @Test
    fun `lines for the user are few, short and plain`() {
        assertEquals(
            listOf("A louder doorbell", "Photos in a message"),
            plainLines("A louder doorbell\nPhotos in a message"),
        )
        for (nothing in listOf('\u0000', '\u0007', '\t', '\u200b', '\u202e')) {
            val said = listOf("", "  one$nothing two$nothing ", "$nothing", "$nothing three")
            for (ends in listOf("\n", "\r\n", "\r")) {
                assertEquals(listOf("one two", "three"), plainLines(said.joinToString(ends)))
            }
        }
        assertEquals(List(MOST_LINES) { "$it" }, plainLines(List(99) { "$it" }.joinToString("\n")))
        val long = plainLines("word 🌹 ".repeat(500_000)).single()
        assertTrue(long.codePointCount(0, long.length) in 90..LINE_LENGTH)
        assertEquals(emptyList<String>(), plainLines("\n \n\u0000"))
        assertTrue(plainLines("🌹".repeat(300_000)).single().all { it.isSurrogate() })
    }
}
