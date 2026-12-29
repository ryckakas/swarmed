package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.page.ScriptedPage.Companion.draft
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * What becomes of the text that is kept once a page has said so much at once that something of it was
 * passed over. Nobody knows then whether that was the word that a text is being sent.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PassedOverTest : StartsPages() {
    /** A page of an app that can hold little of what is not read yet. */
    private class App(
        private val test: TestScope,
        private val files: StartedApp,
    ) {
        val bridge = Bridged(test, files.opens(), files.ui, HEAP)
        val page = bridge.opens()
        val disk get() = files.disk
        val drafts get() = files.ui.drafts
        val typed get() = files.typed

        /** What the disk had as each press came to the link. */
        val found = mutableListOf<Map<String, String>>()

        init {
            bridge.link.answers = { request ->
                if (request.press != null) found += typed
                said("7")
            }
            page.says(ScriptedPage.DRAFTS)
        }

        /** So much that nothing more is taken until some of it was read. */
        fun saysTooMuch() = repeat(MANY) { page.calls.hears("""{"type":"layers","open":0}""") }

        fun reads() = test.runCurrent()

        /** What the next page is given, by its place. */
        fun next(): Map<String, String> {
            val next = bridge.loads()
            next.says(HELLO)
            val hello = next.told("hello").single()
            val drafts = hello.optJSONArray("drafts") ?: return emptyMap()
            return List(drafts.length(), drafts::getJSONObject)
                .associate { it.getString("place") to it.getString("text") }
        }
    }

    private fun with(does: suspend TestScope.(App) -> Unit) =
        started { files ->
            files.follows(ScriptedUiHost(one).apply { comes() })
            does(App(this, files))
        }

    @Test
    fun `once the mark of a text was passed over its press finds nothing on the disk`() =
        with { app ->
            app.page.types(MESSAGE, TEXT)
            app.page.types(OTHER, "Plant a hedge")
            assertEquals(2, app.typed.size)
            app.disk.holds()
            app.saysTooMuch()
            app.page.calls.hears(draft(MESSAGE, SENT))
            app.reads()
            assertTrue(app.drafts.onPage.isUnheard.value)
            app.page.presses(1)
            assertEquals("it waits for that", emptyList<Any>(), app.found)
            app.disk.goesOn()
            app.reads()
            assertEquals(listOf(emptyMap<String, String>()), app.found)
            assertEquals("200 7", app.page.of(1))
            assertEquals(emptyMap<String, String>(), app.next())
        }

    @Test
    fun `nor does a text come back whose end was passed over`() =
        with { app ->
            app.page.types(MESSAGE, SENT)
            app.page.types(OTHER, "Plant a hedge")
            app.saysTooMuch()
            app.page.calls.hears(draft(MESSAGE, null))
            app.reads()
            assertEquals("no other either", emptyMap<String, String>(), app.typed)
            assertEquals(emptyMap<String, String>(), app.next())
        }

    @Test
    fun `what the page says after that is not kept, and the next page starts afresh`() =
        with { app ->
            assertTrue(app.drafts.isInHand)
            app.page.types(MESSAGE, TEXT)
            // It never fits.
            app.page.types(OTHER, "a".repeat(HEAP.toInt()))
            assertTrue(app.drafts.onPage.isUnheard.value)
            assertFalse("text goes with this page", app.drafts.isInHand)
            app.page.types(MESSAGE, "Please water")
            app.page.says(ScriptedPage.DRAFTS)
            assertEquals(emptyMap<String, String>(), app.typed)
            assertFalse(app.drafts.isInHand)

            val next = app.bridge.opens()
            assertFalse(app.drafts.onPage.isUnheard.value)
            next.says(ScriptedPage.DRAFTS)
            next.types(MESSAGE, TEXT)
            assertTrue(app.drafts.isInHand)
            assertEquals(mapOf(MESSAGE to TEXT), app.typed)
            app.page.types(MESSAGE, "a".repeat(HEAP.toInt()))
            assertEquals("the one before counts no more", mapOf(MESSAGE to TEXT), app.typed)
            assertFalse(app.drafts.onPage.isUnheard.value)
        }

    /** All in a row count once, but not across a hello, after which the page is another. */
    @Test
    fun `it counts again for a page that says hello before the first time was read`() =
        with { app ->
            repeat(2) { app.page.calls.hears("a".repeat(HEAP.toInt())) }
            app.page.calls.hears(HELLO)
            app.page.calls.hears(draft(MESSAGE, TEXT))
            app.page.calls.hears("a".repeat(HEAP.toInt()))
            app.reads()
            assertTrue(app.drafts.onPage.isUnheard.value)
            assertEquals(emptyMap<String, String>(), app.typed)
        }

    @Test
    fun `what was said before is still read, and a press that fits goes out`() =
        with { app ->
            app.page.calls.hears("""{"type":"layers","open":1}""")
            app.page.calls.hears("a".repeat(HEAP.toInt()))
            app.reads()
            assertTrue(app.page.calls.takesBack.value)
            app.page.presses(1)
            assertEquals(1, app.found.size)
        }

    private companion object {
        const val HELLO = """{"type":"hello","speaks":[1]}"""
        const val MESSAGE = "1/message/12"
        const val OTHER = "1/new-task/Garden shed"
        const val TEXT = "Please water the roses"
        const val SENT = "sending: Please water the roses"

        /** An eighth of it may wait. */
        const val HEAP = 8_192L
        const val MANY = 100
    }
}
