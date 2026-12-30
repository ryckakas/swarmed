package dev.kauneckas.swarmed.page

import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.rust.Standing
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith

/** That the page and the app hear each other, and that nothing else in the page is heard. */
@RunWith(AndroidJUnit4::class)
class BridgeOnAndroidTest : ShowsThePage() {
    @Test
    fun the_page_is_heard_and_no_frame_in_it_whatever_kind_it_is() {
        showPage()
        // Most of these frames would not even come.
        comesAnew(::LetsAnyFrame)
        web.says("addFrames()")
        val own = listOf("same_address", "half_sandboxed", "srcdoc")
        val others = listOf("sandboxed", "srcdoc_sandboxed")
        web.until("spoke.size === ${own.size + others.size}")
        val spoke = JSONObject(web.says("JSON.stringify(Object.fromEntries(spoke))"))
        for (name in others) assertEquals("$name has the object", false, spoke[name])
        // WebView gives the object to each frame of the page's own address: they did ask.
        for (name in own) assertEquals("$name has the object", true, spoke[name])
        // LeftOutTest hears these two too, where the app does not say what a frame may load.
        for (name in listOf("blob", "data")) assertFalse("$name is there", spoke.has(name))

        // What the page asks for after them comes after them.
        web.says("show('of_the_page')")
        web.until("answer !== null")
        assertEquals(listOf("of_the_page"), host.commands)
    }

    @Test
    fun a_page_that_loads_itself_again_is_a_new_one_with_a_way_of_its_own() {
        showPage()
        web.says("show('first')")
        web.until("answer !== null")
        for ((number, before) in listOf("", "location.hash = 'a'").withIndex()) {
            val again = number + 2
            web.says("[$before, location.reload()]")
            until("load $again is on the screen") { drew() == again }
            assertEquals("true", web.says("told[0].type === 'hello' && told[0].picked === 1"))
            assertEquals("null", web.says("answer"))
            // It counts from 1 again, as the one before did.
            web.says("show('again')")
            web.until("answer !== null")
            assertEquals(again, loads.begun.value)
        }
        assertEquals(listOf("first", "again", "again"), host.commands)
    }

    @Test
    fun an_answer_of_5_mb_comes_whole_and_in_order() {
        val text =
            buildString {
                var line = 0
                while (length < LARGE) append("line ${line++} $AWKWARD\n")
            }
        host.answer = { text }
        showPage()
        web.says("measure('large')")
        web.until("answer !== null")
        val bytes = text.toByteArray()
        assertEquals("${bytes.size} ${sha256(bytes)}", web.says("answer"))
    }

    @Test
    fun what_the_app_says_while_the_page_is_hidden_arrives() {
        showPage()
        web.until(STANDS_UP)
        rule.scenario.moveToState(Lifecycle.State.CREATED)
        link.value = Standing.Reaching(null)
        rule.scenario.moveToState(Lifecycle.State.RESUMED)
        web.until("told.at(-1).type === 'standing' && !told.at(-1).up")
        assertEquals("true", web.says("wasHidden"))
        link.value = TestPage.up
        web.until(STANDS_UP)
    }

    private companion object {
        const val LARGE = 5 * 1024 * 1024

        /** What JSON writes in another way, or what is two units long. */
        const val AWKWARD = """🌹 ä " \ </script>"""
        const val STANDS_UP = "told.at(-1).type === 'standing' && told.at(-1).up"
    }
}
