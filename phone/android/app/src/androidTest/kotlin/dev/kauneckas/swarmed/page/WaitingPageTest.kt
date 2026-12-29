package dev.kauneckas.swarmed.page

import android.os.SystemClock
import android.view.View
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.hosts.HostId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** What Android's own WebView does with a host's page while another host's is shown, and after. */
@RunWith(AndroidJUnit4::class)
class WaitingPageTest : ShowsThePage() {
    private lateinit var first: OnePage

    @Before
    fun shows() {
        showPage(HostId(ByteArray(32) { 1 }))
        first = shown
    }

    /** The page of another host is shown, and [first] waits. */
    private fun another(): OnePage {
        showBeside(HostId(ByteArray(32) { 2 }))
        return shown
    }

    @Test
    fun what_was_typed_is_still_there_after_there_and_back() {
        val web = first.web
        // The keyboard's app takes the keys as soon as it is there, and would begin with a capital.
        web.says("add('textarea', { id: 'draft', autocapitalize: 'off' })")
        onMain { web.requestFocus() }
        web.says("draft.focus()")
        untilMeant()
        instrumentation.sendStringSync(TYPED)
        web.until("draft.value === '$TYPED'")

        val second = another()
        second.web.says("add('textarea', { id: 'draft' })")
        assertEquals("", second.web.says("draft.value"))
        showAgain(first)
        assertSame(web, first.web)
        assertEquals(TYPED, web.says("draft.value"))
        assertFalse(first.page.hasLostText)
        web.says("show('after_there_and_back')")
        web.until("answer !== null")
        assertEquals("over the new link", listOf("after_there_and_back"), host.commands)
    }

    @Test
    fun each_host_s_page_has_a_renderer_of_its_own_and_that_of_the_one_that_waits_goes_first() {
        val second = another()
        assertNotSame(first.renderer(), second.renderer())
        onMain {
            assertEquals(WebView.RENDERER_PRIORITY_WAIVED, first.web.rendererRequestedPriority)
            assertTrue(first.web.rendererPriorityWaivedWhenNotVisible)
            assertEquals(WebView.RENDERER_PRIORITY_IMPORTANT, second.web.rendererRequestedPriority)
            assertEquals(View.INVISIBLE, first.web.visibility)
        }
        showAgain(first)
        onMain {
            assertEquals(WebView.RENDERER_PRIORITY_IMPORTANT, first.web.rendererRequestedPriority)
            assertFalse(first.web.rendererPriorityWaivedWhenNotVisible)
            assertEquals(View.VISIBLE, first.web.visibility)
        }
    }

    @Test
    fun the_end_of_the_waiting_page_s_renderer_leaves_the_shown_page_and_the_app() {
        val second = another()
        val (gone, stays) = first.web to second.web
        first.ends()
        until("the page that waited is closed") { !first.isInView }
        second.speaks("after_the_end")
        assertSame(stays, second.web)
        assertTrue("the app can say so", first.page.hasLostText)

        showAgain(first)
        assertNotSame(gone, first.web)
        first.speaks("anew")
    }

    @Test
    fun the_app_stays_when_the_renderers_of_both_pages_end() {
        val second = another()
        val before = second.web
        first.ends()
        second.ends()
        until("the shown page has another WebView") { second.isInView && second.web !== before }
        untilSeen()
        second.speaks("again")
        assertFalse("the other gets one once it is shown", first.isInView)
        showAgain(first)
        first.speaks("again_too")
    }

    /** Android ends the app too, unless each WebView that had this renderer says that it need not. */
    @Test
    fun the_renderer_of_a_forgotten_host_ends_and_leaves_the_other_page_and_the_app() {
        val second = another()
        second.web.says("add('textarea', { id: 'draft' }).value = '$TYPED'")
        val stays = second.web
        forget(first)
        second.speaks("after_the_waiting_one")
        assertSame(stays, second.web)
        assertEquals(TYPED, second.web.says("draft.value"))

        showBeside(HostId(ByteArray(32) { 3 }))
        forget(shown)
        showLast(second)
        assertSame(stays, second.web)
        assertEquals(TYPED, second.web.says("draft.value"))
        second.speaks("after_the_shown_one")
    }

    /**
     * How often the timers of a page that waits still come is WebView's own to say, so it is told and
     * not held to anything.
     */
    @Test
    fun the_shown_page_s_timers_go_on_and_the_other_s_do_once_it_is_back() {
        first.counts()
        val second = another()
        second.counts()
        first.web.until("document.hidden")
        assertEquals("false", second.web.says("document.hidden"))
        // What was under way as it was paused may still come.
        SystemClock.sleep(A_MOMENT)
        val (ticks, frames) = first.counted()
        val (shownTicks, shownFrames) = second.counted()
        SystemClock.sleep(A_WHILE)
        val (ticksThen, framesThen) = first.counted()
        val (shownTicksThen, shownFramesThen) = second.counted()
        tell(
            "In ${A_WHILE / 1000} s a timer for every $EVERY ms came ${ticksThen - ticks} times " +
                "in the page that waits, and ${shownTicksThen - shownTicks} in the one shown",
        )
        assertEquals("nothing is drawn for nobody", frames, framesThen)
        assertTrue("$shownFrames, $shownFramesThen", shownFramesThen > shownFrames)
        // A slow emulator keeps up with half of them.
        val fewest = A_WHILE / EVERY / 2
        assertTrue("$shownTicks, $shownTicksThen", shownTicksThen - shownTicks > fewest)

        showAgain(first)
        first.web.until("!document.hidden")
        val back = first.counted().first
        SystemClock.sleep(A_WHILE)
        assertTrue("$back, ${first.counted().first}", first.counted().first - back > fewest)
        second.web.until("document.hidden")
    }

    @Test
    fun a_touch_right_as_the_page_comes_into_sight_does_nothing_and_a_later_one_presses() {
        val before = SystemClock.uptimeMillis()
        val second = another()
        second.web.says("offer('photo', 'one').onclick = null")
        second.web.until("isShown")
        // This finger was down before the page was there, however long it stays.
        touchAtOnce(began = before)
        SystemClock.sleep(A_MOMENT)
        assertEquals("0", second.web.says("clicks"))
        touch()
        second.web.until("clicks === 1")

        // And one that comes down right after. A slow emulator may take longer than the time it has.
        val hides = SystemClock.uptimeMillis()
        first.web.says("offer('photo', 'one').onclick = null")
        showAgain(first)
        val down = SystemClock.uptimeMillis()
        touchAtOnce(began = down)
        if (down - hides >= Touches.GUARD.inWholeMilliseconds) {
            tell("NOT CHECKED here: a touch in the first half second, as the page took longer")
        } else {
            SystemClock.sleep(A_MOMENT)
            assertEquals("0", first.web.says("clicks"))
        }
        first.web.until("isShown")
        touch()
        first.web.until("clicks > 0")
    }

    private fun OnePage.renderer() = onMain { checkNotNull(web.webViewRenderProcess) }

    private fun OnePage.ends() = onMain { checkNotNull(web.webViewRenderProcess).terminate() }

    /** It still asks its host for something, and gets it. */
    private fun OnePage.speaks(command: String) {
        web.says("show('$command')")
        until("$command is asked for") { command in host.commands }
        web.until("answer !== null")
    }

    /** Has the page count how often a timer comes, and how many frames it draws. */
    private fun OnePage.counts() {
        web.says("self.ticks = 0")
        web.says("self.frames = 0")
        web.says("setInterval(() => { ticks += 1; }, $EVERY)")
        web.says("(function draws() { frames += 1; requestAnimationFrame(draws); })()")
        web.until("ticks > 0 && frames > 1")
    }

    private fun OnePage.counted(): Pair<Long, Long> =
        web.says("ticks").toLong() to web.says("frames").toLong()

    private companion object {
        const val TYPED = "still here"
        const val EVERY = 100L
        const val A_MOMENT = 500L
        const val A_WHILE = 5_000L
    }
}
