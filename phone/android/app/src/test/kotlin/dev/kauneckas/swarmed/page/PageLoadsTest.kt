package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.page.ScriptedView.Companion.HELLO
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** One WebView, whose page is loaded by the app and then by itself, however that came about. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageLoadsTest : StartsPages() {
    @Test
    fun `each load of the root page is a page of its own, however it came about`() =
        loading { web, _ ->
            assertNull(web.loads.page.value)
            assertEquals("index.html of one", web.root())
            val first = web.loads.page.value
            assertEquals(1, web.loads.begun.value)
            assertEquals("index.html of one", web.root())
            assertNotSame(first, web.loads.page.value)
            assertEquals(2, web.loads.begun.value)
        }

    @Test
    fun `a new load gets the newer version, and all its files are of that one`() =
        loading { web, host ->
            web.root()
            web.says(HELLO, "first")
            host.comes(two)
            runCurrent()
            assertEquals("assets/main.js of one", web.loads.file("/assets/main.js")?.text())
            assertEquals(two.fingerprint, web.told("first", "ui").single().getString("fingerprint"))
            assertEquals("index.html of two", web.root())
            assertEquals("assets/main.js of two", web.loads.file("/assets/main.js")?.text())
        }

    @Test
    fun `the page before may press and hear until the new one speaks, and then no more`() =
        loading { web, _ ->
            web.root()
            web.says(HELLO, "first")
            val before = checkNotNull(web.loads.speaking.value)
            web.root()
            web.says(layers(1), "first")
            assertSame(before, web.loads.speaking.value)
            assertTrue(before.takesBack.value)

            web.says(HELLO, "second")
            val now = checkNotNull(web.loads.speaking.value)
            assertNotSame(before, now)
            assertFalse(before.takesBack.value)
            web.log.clear()
            web.says(layers(1), "first")
            assertSame(now, web.loads.speaking.value)
            assertFalse(now.takesBack.value)
            assertEquals(emptyList<Any>(), web.log)
            web.says(layers(1), "second")
            assertTrue(now.takesBack.value)
            now.back()
            runCurrent()
            assertEquals(listOf("second"), web.log.map { (way, _) -> way })
        }

    /** Nothing in a request says which document asks. */
    @Test
    fun `a page that stops its own load gets the files of that load from then on`() =
        loading { web, host ->
            web.root()
            web.says(HELLO, "first")
            val first = web.loads.speaking.value
            host.comes(two)
            runCurrent()
            web.root()
            web.says(layers(1), "first")
            assertSame("it is still there", first, web.loads.speaking.value)
            assertEquals("assets/main.js of two", web.loads.file("/assets/main.js")?.text())
        }

    @Test
    fun `the files of the page before stay until the new one speaks`() =
        loading { web, host ->
            web.root()
            web.says(HELLO, "first")
            host.comes(two)
            runCurrent()
            web.root()
            runCurrent()
            assertEquals(setOf(one.fingerprint, two.fingerprint), versions())
            web.says(HELLO, "second")
            runCurrent()
            assertEquals(setOf(two.fingerprint), versions())
        }

    @Test
    fun `a load that never spoke leaves nothing behind once there is another`() =
        loading { web, host ->
            web.root()
            host.comes(two)
            runCurrent()
            web.root()
            runCurrent()
            assertEquals(setOf(two.fingerprint), versions())
        }

    @Test
    fun `the first layers of a load say that it is drawn, once, and by its number`() =
        loading { web, _ ->
            web.root()
            assertNull(web.says(HELLO, "first"))
            assertEquals(1, web.says(layers(0), "first"))
            assertNull(web.says(layers(0), "first"))
            web.root()
            assertNull(web.says(layers(0), "first"))
            assertNull(web.says(HELLO, "second"))
            assertEquals(2, web.says(layers(0), "second"))
        }

    @Test
    fun `a page that is still empty may say all else, and is not drawn by that`() =
        loading { web, _ ->
            web.root()
            assertNull(web.says(HELLO, "first"))
            for (said in BEFORE_IT_IS_DRAWN) assertNull(said, web.says(said, "first"))
            assertEquals(1, web.says(layers(0), "first"))
        }

    /** One of a host that was not updated yet: it says it as soon as it has the app's hello. */
    @Test
    fun `an older page is drawn too, whether it says its layers before all else or after it`() =
        loading { web, _ ->
            web.root()
            web.says(HELLO, "first")
            assertEquals(1, web.says(layers(0), "first"))
            for (said in BEFORE_IT_IS_DRAWN) assertNull(said, web.says(said, "first"))
            web.root()
            web.says(HELLO, "second")
            for (said in BEFORE_IT_IS_DRAWN) web.says(said, "second")
            assertEquals(2, web.says(layers(0), "second"))
        }

    @Test
    fun `what only looks like layers says nothing of the page`() =
        loading { web, _ ->
            web.root()
            assertNull("before its hello", web.says(layers(0), "first"))
            web.says(HELLO, "first")
            val long = """{"type":"layers","open":0,"more":"${"a".repeat(64)}"}"""
            for (said in listOf("""{"type":"layers"}""", """{"type":"layers","open":-1}""", long)) {
                assertNull(said, web.says(said, "first"))
            }
            val most = """{"type":"layers","open":9007199254740991}"""
            assertEquals(1, web.says(most, "first"))
        }

    /** The way back alone tells the pages apart, should WebView once ask for no root page. */
    @Test
    fun `another way back is another page, also without a load that was seen`() =
        loading { web, _ ->
            web.root()
            web.says(HELLO, "first")
            val before = web.loads.speaking.value
            web.says(HELLO, "second")
            assertNotSame(before, web.loads.speaking.value)
            assertEquals("assets/main.js of one", web.loads.file("/assets/main.js")?.text())
            assertEquals(1, web.told("second", "hello").size)
        }

    @Test
    fun `nothing that is said before a load counts`() =
        loading { web, _ ->
            assertNull(web.says(HELLO, "first"))
            assertNull(web.loads.speaking.value)
            assertNull(web.loads.file("/assets/main.js"))
            assertEquals(emptyList<Any>(), web.log)
        }

    @Test
    fun `it is noted when there is nothing to load the page from`() =
        loading(comes = false) { web, _ ->
            assertFalse(web.loads.missed.value)
            assertNull(web.root())
            assertTrue(web.loads.missed.value)
            assertEquals(0, web.loads.begun.value)
        }

    @Test
    fun `once it is closed nothing is given, heard or said any more`() =
        loading { web, host ->
            web.root()
            web.says(HELLO, "first")
            host.comes(two)
            runCurrent()
            web.loads.close()
            runCurrent()
            assertNull(web.loads.speaking.value)
            assertNull(web.loads.file("/assets/main.js"))
            assertEquals(setOf(two.fingerprint), versions())
            web.log.clear()
            assertNull(web.says(HELLO, "second"))
            assertNull(web.root())
            assertEquals(emptyList<Any>(), web.log)
        }

    @Test
    fun `every field needs no word until there was a document, and then each a good one`() =
        loading { web, _ ->
            web.root()
            web.says(HELLO, "first")
            val (none, other) = listOf(PHOTOS) to listOf("*/*")
            assertEquals(none, web.loads.photosFor(none))
            assertEquals("whatever it is", other, web.loads.photosFor(other))
            assertEquals("also with a word", none, web.loads.photosFor(web.announced("first")))

            assertNotNull(web.loads.view("/1122"))
            for (accepts in listOf(none, other, listOf(PHOTOS, "${FieldWord.KIND}a"))) {
                assertEquals("$accepts", emptyList<String>(), web.loads.photosFor(accepts))
            }
            val field = web.announced("first")
            assertEquals(none, web.loads.photosFor(field))
            assertEquals("for one alone", emptyList<String>(), web.loads.photosFor(field))
        }

    @Test
    fun `a word goes with its page and as another host is shown, and a field needs one still`() =
        loading { web, _ ->
            web.root()
            web.says(HELLO, "first")
            assertNotNull(web.loads.view("/1122"))
            val before = web.announced("first")
            web.root()
            assertEquals("loaded anew", emptyList<String>(), web.loads.photosFor(before))
            web.says(HELLO, "second")
            assertEquals(emptyList<String>(), web.loads.photosFor(listOf(PHOTOS)))
            val waits = web.announced("second")
            web.loads.forgetsWords()
            assertEquals("while it waits", emptyList<String>(), web.loads.photosFor(waits))
            assertEquals(listOf(PHOTOS), web.loads.photosFor(web.announced("second")))
        }

    @Test
    fun `a page has a document in it from the first one until it is loaded anew`() =
        loading { web, _ ->
            assertFalse(web.loads.hasDocuments)
            web.root()
            assertFalse(web.loads.hasDocuments)
            assertNotNull(web.loads.view("/1122"))
            assertTrue(web.loads.hasDocuments)
            web.root()
            assertFalse(web.loads.hasDocuments)
        }

    /** What the field takes that the page opens now, with the word that it is given for it. */
    private fun Loading.announced(way: String): List<String> {
        says("""{"type":"choosing"}""", way)
        return listOf(PHOTOS, FieldWord.KIND + told(way, "choose").last().getString("word"))
    }

    private fun loading(
        comes: Boolean = true,
        does: suspend TestScope.(Loading, ScriptedUiHost) -> Unit,
    ) = started { app ->
        val host = ScriptedUiHost(one)
        app.follows(host)
        if (comes) host.comes()
        runCurrent()
        does(Loading(this, app.ui), host)
    }

    private companion object {
        /** What a page says of itself, and what it asks its host, before anything of it is there. */
        val BEFORE_IT_IS_DRAWN =
            listOf(
                """{"type":"newer","text":"Photos"}""",
                """{"type":"ask","id":1,"method":"GET","path":"/api","headers":{},"pieces":0}""",
                """{"type":"look","text":"dark","background":"#1a1420"}""",
            )
    }
}
