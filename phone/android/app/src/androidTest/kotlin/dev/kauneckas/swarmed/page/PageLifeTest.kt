package dev.kauneckas.swarmed.page

import android.util.Log
import android.view.KeyEvent
import android.webkit.WebView
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/** What becomes of a page that ends, or that the user leaves, and what is left of it. */
@RunWith(AndroidJUnit4::class)
class PageLifeTest : ShowsThePage() {
    @Test
    fun the_page_is_back_after_its_renderer_was_ended() {
        showPage()
        val before = web
        onMain { checkNotNull(before.webViewRenderProcess).terminate() }
        until("there is another WebView") { onMain { runCatching { web }.getOrNull() } != before }
        untilSeen()
        assertNotSame(before, web)
        web.says("show('again')")
        web.until("answer !== null")
        assertEquals(listOf("again"), host.commands)
    }

    @Test
    fun back_closes_the_layers_then_leaves_the_app_and_never_goes_through_the_history() {
        showPage()
        web.says("add('iframe', { id: 'inside', src: '/frame.html?a' })")
        web.until("inside.contentWindow.location.search === '?a'")
        web.says("inside.contentWindow.location.assign('/frame.html?b')")
        web.until("inside.contentWindow.location.search === '?b'")
        web.says("history.pushState(1, '')")
        val steps = steps(web)
        assertTrue("the history has something to go back to: $steps", steps.last > 0)

        web.says("openLayers(2)")
        for (left in listOf(1, 0)) {
            back(isPages = true)
            web.until("layers === $left")
        }
        assertEquals(steps, steps(web))
        assertEquals("1", web.says("history.state"))
        assertEquals("?b", web.says("inside.contentWindow.location.search"))

        back(isPages = false)
        until("the app is left") { rule.scenario.state != Lifecycle.State.RESUMED }
    }

    /** From the first page of its history to the one it is at. */
    private fun steps(web: WebView): IntRange =
        onMain { web.copyBackForwardList().let { 0..it.currentIndex } }

    /** Presses Back, once Android has heard from the app whether that is the page's. */
    private fun back(isPages: Boolean) {
        until("Back is the page's: $isPages") {
            var asks: Boolean? = null
            rule.scenario.onActivity { asks = it.onBackPressedDispatcher.hasEnabledCallbacks() }
            asks == isPages
        }
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
    }

    @Test
    fun nothing_of_a_conversation_is_left_on_the_disk_or_in_the_log() {
        // The search is made of the same parts for all of them, and has to find the last two.
        val said = mark()
        val kept = mark()
        val logged = mark()
        host.answer = { "\"$said\"" }
        showPage()
        web.says("show('session_events')")
        web.until("answer?.includes('$said')")
        web.says("console.log(answer)")
        web.says("console.error(new Error(answer))")
        web.says("Promise.reject(new Error(answer)) && 1")
        host.views["view"] = TestView.view("console.log('$said'); undefined.$said;")
        web.addView("view")
        assertEquals(said, web.saysIn("view", "history.pushState('$said', '') ?? history.state"))
        web.says("history.pushState({ answer }, answer)")
        web.says("localStorage.setItem('kept', '$kept')")
        Log.i("a test", logged)

        until("what the page keeps is on the disk") { app.holding(kept).isNotEmpty() }
        rule.scenario.moveToState(Lifecycle.State.CREATED)
        assertEquals("while it is there", emptyList<File>(), app.holding(said))
        // Android takes long to end a screen that is out of sight.
        rule.scenario.moveToState(Lifecycle.State.RESUMED)
        rule.scenario.close()
        assertEquals("once it is gone", emptyList<File>(), app.holding(said))

        val log = logWith(said, logged)
        assertTrue("the search finds what is in the log", log.any { logged in it })
        assertEquals(emptyList<String>(), log.filter { said in it })
    }
}
