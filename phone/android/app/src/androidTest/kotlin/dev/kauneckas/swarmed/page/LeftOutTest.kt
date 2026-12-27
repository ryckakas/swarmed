package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * That a page does not get what it has no use for. As in [WaysOutTest], a bare WebView is asked first:
 * there the page has it, and it works.
 */
@RunWith(AndroidJUnit4::class)
class LeftOutTest : ShowsThePage() {
    @Test
    fun neither_the_page_nor_a_frame_in_it_gets_what_it_has_no_use_for() {
        val bare = showBare().apply { loadPage() }
        assertTrue("the page has none of it anyway", bare.says(UNUSED) != NONE)
        assertTrue("a frame has none of it anyway", unusedOfFrames(bare).none { it.value == NONE })
        val heard = Listener()
        assertEquals("made", bare.says("tryUnused(self, '${heard.udp}')"))
        until("it works") { heard.heard }
        onMain { bare.destroy() }

        showPage()
        assertEquals(NONE, web.says(UNUSED))
        val left = unusedOfFrames(web).filterValues { it != NONE }
        assertEquals(emptyMap<String, String>(), left)
        val unheard = Listener()
        val said = web.says("tryUnused(self, '${unheard.udp}')")
        assertTrue(said, said.startsWith("TypeError"))
        val own = inOwnDocuments { "JSON.stringify(unusedOf(own.$it))" }
        assertEquals(own.mapValues { NONE }, own)
        Thread.sleep(LONG_ENOUGH)
        assertFalse(unheard.heard)
    }

    @Test
    fun the_page_connects_to_nothing_that_is_not_on_its_list() {
        val open = showBare().apply { loadPage() }
        val heard = Listener()
        assertEquals("made", open.says("tryUnusedInAFrame('${heard.udp}')"))
        until("it works") { heard.heard }
        onMain { open.destroy() }

        val listed = showBare(mapOf(LIST to "(response-origin)")).apply { loadPage() }
        val refusal = listed.says("tryUnusedInAFrame('${Listener().udp}')")
        onMain { listed.destroy() }

        showPage()
        val unheard = Listener()
        if (refusal == "made") {
            tell("This WebView does not know the header $LIST, so only the script is looked at.")
            assertEquals(NONE, web.says(UNUSED))
            return
        }
        assertTrue(refusal, LIST in refusal)
        assertEquals(refusal, web.says("tryUnusedInAFrame('${unheard.udp}')"))
        val said = inOwnDocuments { "tryUnusedInAFrame('${unheard.udp}', own.$it.document)" }
        assertEquals(said.mapValues { refusal }, said)
        Thread.sleep(LONG_ENOUGH)
        assertFalse(unheard.heard)
    }

    /** What [script] says of each document of the page's own address that the page has in a frame. */
    private fun inOwnDocuments(script: (String) -> String): Map<String, String> {
        web.says("addOwnDocuments()")
        web.until("own !== null")
        val names = JSONArray(web.says("JSON.stringify(Object.keys(own))"))
        return List(names.length(), names::getString).associateWith { web.says(script(it)) }
    }

    private fun WebView.loadPage() {
        onMain { loadUrl("$PAGE_ADDRESS/") }
        until("typeof tryUnused === 'function'")
    }

    /** For each frame that ran, what it has of it. The app does not load each kind of them. */
    private fun unusedOfFrames(web: WebView): Map<String, String> {
        web.says("addFrames()")
        web.until("Object.keys(unusedOfFrames).length >= $FRAMES")
        val said = JSONObject(web.says("JSON.stringify(unusedOfFrames)"))
        return said.keys().asSequence().associateWith { said[it].toString() }
    }

    private companion object {
        const val UNUSED = "JSON.stringify(unusedOf(self))"
        const val NONE = "[]"
        const val LIST = "Connection-Allowlist"
        const val FRAMES = 5
        const val LONG_ENOUGH = 2_000L
    }
}
