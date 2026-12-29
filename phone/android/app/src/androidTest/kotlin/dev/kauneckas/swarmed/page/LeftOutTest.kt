package dev.kauneckas.swarmed.page

import android.app.Activity
import android.app.Instrumentation.ActivityMonitor
import android.app.Instrumentation.ActivityResult
import android.content.IntentFilter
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
        tell("What the app takes away of what this WebView has: ${bare.says(UNUSED)}")
        val had = unusedOfFrames(bare, ALL_FRAMES)
        assertTrue("a frame has none of it anyway", had.none { it.value == NONE })
        val heard = Listener()
        assertEquals("made", bare.says("tryUnused(self, '${heard.udp}')"))
        until("it works") { heard.heard }
        onMain { bare.destroy() }

        showPage()
        assertEquals(NONE, web.says(UNUSED))
        val left = unusedOfFrames(web, FRAMES).filterValues { it != NONE }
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

    /**
     * The app's script does not run in a frame that has nothing loaded, so there a page still finds
     * what opens files. It comes to nothing all the same, since the app refuses it. That the touch
     * counted and the app was asked is in the name of the error: without a touch it is another.
     */
    @Test
    fun what_an_empty_frame_still_has_opens_no_files() {
        showPage()
        val has = JSONArray(web.says("JSON.stringify(unusedOf(add('iframe').contentWindow))"))
        tell("What a frame with nothing loaded still has: $has")
        if ("Picker" !in "$has") {
            tell("So there is nothing here that could open files.")
            return
        }
        val opened = ActivityMonitor(null as IntentFilter?, NOTHING_CHOSEN, true)
        instrumentation.addMonitor(opened)
        try {
            for (way in web.says("Object.keys(opensFiles)").split(",")) {
                val said = touchedUntilItCounts(way)
                assertTrue("$way: $said", said.startsWith("AbortError: "))
                assertEquals("$way opened something", 0, opened.hits)
            }
        } finally {
            instrumentation.removeMonitor(opened)
        }
    }

    /**
     * What a page is told that opens files in this [way] after a touch.
     *
     * The page and the browser behind it each look for themselves whether there was a touch, and one
     * counts for five seconds. On a slow emulator either may find none, the browser also where the page
     * found one. Then it refuses by itself, each in words of its own, and the app is never asked, so
     * nothing is tested yet: such an answer alone has it touched again. Any other is the result.
     */
    private fun touchedUntilItCounts(way: String): String {
        lateinit var said: String
        for (time in 1..TOUCHES) {
            web.says("seen.length = 0")
            web.says("offer('fromAnEmptyFrame', '$way')")
            web.until("isShown")
            touch()
            web.until("seen.length === 1")
            said = web.says("seen")
            if (!said.startsWith(REFUSED) || NO_TOUCH !in said) break
            tell("$way: touch $time of $TOUCHES did not count. $said")
        }
        return said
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
        until(isWhole("tryUnused"))
    }

    /** For each frame that ran, what it has of it, once [frames] of them have said it. */
    private fun unusedOfFrames(
        web: WebView,
        frames: Int,
    ): Map<String, String> {
        web.says("addFrames()")
        web.until("unusedOfFrames.size >= $frames")
        val said = JSONObject(web.says("JSON.stringify(Object.fromEntries(unusedOfFrames))"))
        return said.keys().asSequence().associateWith { said[it].toString() }
    }

    private companion object {
        const val UNUSED = "JSON.stringify(unusedOf(self))"
        const val NONE = "[]"
        const val LIST = "Connection-Allowlist"

        /** How many frames `addFrames` makes, so that the page hears each kind that there is. */
        const val ALL_FRAMES = 7

        /** Those of them that the app loads: not `blob:` and `data:`. */
        const val FRAMES = 5
        const val LONG_ENOUGH = 2_000L
        const val TOUCHES = 3

        /** How a refusal begins, whoever refuses and why. */
        const val REFUSED = "NotAllowedError: "

        /**
         * What one for want of a touch has in it. The browser says it at once, and the page after the
         * name of what was called. How it goes on depends on the WebView's version.
         */
        const val NO_TOUCH = "User activation"
        val NOTHING_CHOSEN = ActivityResult(Activity.RESULT_CANCELED, null)
    }
}
