package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.page.ScriptedView.Companion.HELLO
import dev.kauneckas.swarmed.rust.AskFailed
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.testTimeSource
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** From a host with a page to the page on the screen, and what is said where it does not come. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageOnScreenTest : StartsUi() {
    @Test
    fun `it comes until it has drawn something, and then is seen for good`() =
        showing {
            assertEquals(PageStands.Comes, it.stands)
            it.view.loads()
            it.view.says(HELLO)
            assertEquals(PageStands.Comes, it.stands)
            draws(it, "another way")
            assertEquals(PageStands.Seen, it.stands)
            it.host.goes()
            passes(1.minutes)
            assertEquals(PageStands.Seen, it.stands)
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `nothing is opened in a WebView that is too old, until the user says that it is newer`() =
        showing(before = { misfit = Misfit.Old(99) }) {
            assertStops(it, PageStands.Unfit(Misfit.Old(99)))
            it.web.misfit = null
            tries(it)
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `nothing is opened while the page could ask the network`() =
        showing(before = { shutsOff = false }) {
            assertStops(it, PageStands.Not.NotShutOff)
            it.web.shutsOff = true
            tries(it)
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `there is no WebView before there is something to load, and it is said why not`() =
        showing(comes = false) {
            assertEquals(PageStands.Comes, it.stands)
            it.host.instead = { AskFailed.NoAnswer }
            it.host.comes()
            passes(5.minutes)
            assertEquals("it goes on trying", PageStands.Comes, it.stands)
            assertEquals(0, it.web.opened.size)
            it.host.instead = { null }
            passes(1.minutes)
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `a host without a page is said to have none, and one that gets it later shows it`() =
        showing(comes = false) {
            it.host.link.value = UP
            runCurrent()
            assertEquals(PageStands.Not.NoPage, it.stands)
            it.host.comes(two)
            runCurrent()
            assertEquals(PageStands.Comes, it.stands)
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `it waits with the WebView until the user has the app before them`() =
        showing(inUse = false) {
            passes(1.minutes)
            assertEquals(0, it.web.opened.size)
            assertFalse("nor does it ask WebView whether it will do", it.web.isLoaded)
            assertEquals(PageStands.Comes, it.stands)
            it.inUse.value = true
            runCurrent()
            assertEquals(1, it.web.opened.size)
        }

    @Test
    fun `a page that draws nothing is said to, may yet draw, and is made anew on a press`() =
        showing {
            it.view.loads()
            passes(LONGEST - 1.seconds)
            assertEquals(PageStands.Comes, it.stands)
            passes(2.seconds)
            assertEquals(PageStands.Not.DrawsNothing, it.stands)
            assertFalse(it.view.isClosed)
            draws(it)
            assertEquals(PageStands.Seen, it.stands)

            it.view.loads()
            passes(LONGEST + 1.seconds)
            assertEquals("also when it loads itself", PageStands.Not.DrawsNothing, it.stands)
            val before = it.view
            tries(it)
            assertTrue(before.isClosed)
            assertNotSame(before, it.view)
        }

    /** Such as one whose screens fail as they are drawn, with all of it here and the link up. */
    @Test
    fun `a page that speaks and asks but never has its screens there is said to draw nothing`() =
        showing {
            speaks(it, "first")
            passes(LONGEST - 1.seconds)
            assertEquals(PageStands.Comes, it.stands)
            passes(2.seconds)
            assertEquals(PageStands.Not.DrawsNothing, it.stands)
            val before = it.view
            tries(it)
            assertTrue(before.isClosed)
            assertNotSame(before, it.view)

            draws(it, "second")
            assertEquals(PageStands.Seen, it.stands)
            speaks(it, "third")
            passes(LONGEST + 1.seconds)
            assertEquals("also when it loads itself", PageStands.Not.DrawsNothing, it.stands)
        }

    /** Else a look that stops the page would do so at each start again. */
    @Test
    fun `after a page that draws nothing the next one starts without the kept look`() =
        showing {
            it.look.keep(DARK)
            it.view.loads()
            passes(LONGEST + 1.seconds)
            assertEquals(PageStands.Not.DrawsNothing, it.stands)
            assertSame("it may yet draw", DARK, it.look.now.value)
            tries(it)
            assertNull(it.look.now.value)
            assertNull(startsIn(it))

            it.look.keep(DARK)
            draws(it)
            ends(it)
            assertEquals("another is kept as ever", DARK.text, startsIn(it))
        }

    @Test
    fun `a page that draws after all keeps its look, also for the one after it`() =
        showing {
            it.look.keep(DARK)
            it.view.loads()
            passes(LONGEST + 1.seconds)
            assertEquals(PageStands.Not.DrawsNothing, it.stands)
            draws(it)
            it.shows.tryAgain()
            runCurrent()
            assertEquals(2, it.web.opened.size)
            assertEquals(DARK.text, startsIn(it))
        }

    @Test
    fun `after pages that keep ending, or have nothing to load, there is no kept look any more`() =
        showing {
            for ((why, ends) in unseen(it)) {
                it.look.keep(DARK)
                repeat(3) { _ ->
                    assertSame(DARK, it.look.now.value)
                    ends()
                    runCurrent()
                }
                assertEquals(why, it.stands)
                assertNull("$why", it.look.now.value)
                tries(it)
                assertNull(startsIn(it))
            }
        }

    /** Else a text that stops the page would do so at each start. It is the user's all the same. */
    @Test
    fun `after pages that are never seen the next one is given no text, and the one after it is`() =
        showing {
            for ((why, ends) in unseen(it)) {
                draws(it)
                it.view.says(ScriptedPage.draft("1/message/12", "roses"))
                repeat(3) { _ ->
                    ends()
                    runCurrent()
                }
                assertEquals(why, it.stands)
                tries(it)
                startsIn(it)
                assertFalse("$why", it.hello.has("drafts"))
                it.view.says(ScriptedPage.DRAFTS)
                runCurrent()
                assertTrue("the user is told", it.ui.drafts.onPage.isHeldBack.value)
                draws(it)
                ends(it)
                startsIn(it)
                assertTrue("$why", it.hello.has("drafts"))
                it.shows.tryAgain()
                passes(2.minutes)
            }
        }

    @Test
    fun `what the look has no part in leaves it as it is`() =
        showing {
            it.look.keep(DARK)
            it.view.loads()
            it.view.says(TOO_NEW)
            runCurrent()
            assertEquals(PageStands.Not.AppTooOld, it.stands)
            tries(it)
            assertSame(DARK, it.look.now.value)

            it.web.shutsOff = false
            ends(it)
            assertEquals(PageStands.Not.NotShutOff, it.stands)
            it.web.shutsOff = true
            tries(it)
            assertEquals(DARK.text, startsIn(it))
        }

    @Test
    fun `it has as long as its files take, and no time runs in the background`() =
        showing(comes = false) {
            it.host.instead = { path -> if (path == LATE) awaitCancellation() else null }
            it.host.comes()
            runCurrent()
            it.view.loads()
            passes(5.minutes)
            assertEquals(PageStands.Comes, it.stands)
        }

    @Test
    fun `in the background no time runs for the page`() =
        showing {
            it.view.loads()
            passes(1.seconds)
            it.inUse.value = false
            passes(5.minutes)
            assertEquals(PageStands.Comes, it.stands)
            it.inUse.value = true
            passes(LONGEST + 1.seconds)
            assertEquals(PageStands.Not.DrawsNothing, it.stands)
        }

    @Test
    fun `a renderer that goes has another WebView with a new page, but not a third time`() =
        showing {
            draws(it)
            val first = it.view
            val page = first.loads.page.value
            ends(it)
            assertTrue(first.isClosed)
            assertNotSame(first, it.view)
            assertEquals(PageStands.Comes, it.stands)
            draws(it)
            assertEquals(PageStands.Seen, it.stands)
            assertNotSame(page, it.view.loads.page.value)

            ends(it)
            assertEquals(3, it.web.opened.size)
            ends(it)
            assertStops(it, PageStands.Not.KeepsEnding, opened = 3)
            tries(it)
            assertEquals(4, it.web.opened.size)
            ends(it)
            assertEquals("the count begins anew", 5, it.web.opened.size)
        }

    @Test
    fun `a renderer that goes now and then has another each time`() =
        showing {
            repeat(10) { _ ->
                ends(it)
                passes(31.seconds)
            }
            assertEquals(11, it.web.opened.size)
        }

    @Test
    fun `there is one WebView at a time, and none once the screen is gone`() =
        showing {
            ends(it)
            assertEquals(listOf(true, false), it.web.opened.map { view -> view.isClosed })
            val last = it.view
            it.job.cancel()
            runCurrent()
            assertTrue(last.isClosed)
            assertNull(it.shows.inView.value)
            assertNull("closed", last.loads())
        }

    @Test
    fun `a page whose files do not come any more is loaded anew as soon as there is another`() =
        showing(comes = false) {
            it.host.instead = { path -> if (path == LATE) awaitCancellation() else null }
            it.host.comes()
            runCurrent()
            draws(it)
            val before = it.view
            it.host.instead = { null }
            it.host.comes(two)
            runCurrent()
            assertTrue(before.isClosed)
            it.view.loads()
            assertEquals(
                two.fingerprint,
                it.view.loads.page.value
                    ?.ui,
            )
        }

    @Test
    fun `a page that does not understand the app says which is older, and a newer one is loaded`() =
        showing {
            val each =
                listOf("[0]" to PageStands.Not.HostTooOld, "[9]" to PageStands.Not.AppTooOld)
            for ((speaks, why) in each) {
                it.view.loads()
                it.view.says("""{"type":"hello","speaks":$speaks}""", speaks)
                runCurrent()
                assertEquals(why, it.stands)
            }
            passes(5.minutes)
            assertEquals("no word of its own beside that", PageStands.Not.AppTooOld, it.stands)
            val before = it.view
            it.host.comes(two)
            runCurrent()
            assertTrue(before.isClosed)
            assertEquals(PageStands.Comes, it.stands)
        }

    @Test
    fun `a press that came too early tries nothing`() =
        showing {
            it.shows.tryAgain()
            runCurrent()
            val opened = it.web.opened.size
            ends(it)
            assertEquals(opened + 1, it.web.opened.size)
        }

    private fun TestScope.assertStops(
        it: Showing,
        why: PageStands,
        opened: Int = 0,
    ) {
        passes(1.minutes)
        assertEquals(why, it.stands)
        assertEquals(opened, it.web.opened.size)
        assertNull(it.shows.inView.value)
    }

    private fun TestScope.tries(it: Showing) {
        it.shows.tryAgain()
        runCurrent()
        assertEquals(PageStands.Comes, it.stands)
        assertSame(
            it.view,
            it.shows.inView.value
                ?.view,
        )
    }

    private fun TestScope.draws(
        it: Showing,
        way: Any = it.view,
    ) {
        it.view.draws(way)
        runCurrent()
    }

    /** The page is loaded and lives by the app's hello, and says nothing of its screens. */
    private fun TestScope.speaks(
        it: Showing,
        way: Any,
    ) {
        it.view.loads()
        val ask = """{"type":"ask","id":1,"method":"GET","path":"/api","headers":{},"pieces":0}"""
        for (said in listOf(HELLO, """{"type":"newer","text":"Photos"}""", ask)) {
            assertNull(it.view.says(said, way))
        }
        runCurrent()
    }

    /** The text of the look that the app gives the page with its first word, or null for none. */
    private fun TestScope.startsIn(it: Showing): String? {
        it.view.loads()
        it.view.says(HELLO)
        runCurrent()
        return it.hello.optJSONObject("look")?.getString("text")
    }

    /** How a page never comes to be seen, each by what brings that about at the third time. */
    private fun unseen(it: Showing): Map<PageStands, () -> Any?> =
        mapOf(
            PageStands.Not.KeepsEnding to { it.view.gone.value = true },
            PageStands.Not.DrawsNothing to {
                it.view.loads.close()
                it.view.loads()
            },
        )

    private fun TestScope.ends(it: Showing) {
        it.view.gone.value = true
        runCurrent()
    }

    private fun TestScope.passes(time: Duration) {
        advanceTimeBy(time)
        runCurrent()
    }

    /** One screen on which the page of [host] is to be. */
    private class Showing(
        val host: ScriptedUiHost,
        val web: ScriptedWeb,
        val inUse: MutableStateFlow<Boolean>,
        val shows: PageOnScreen,
        val job: Job,
        val ui: HostUi,
    ) {
        val look get() = ui.look
        val stands get() = shows.stands.value

        /** The WebView that there is now. */
        val view get() = web.opened.last()

        /** The app's first word to the page in it. */
        val hello get() = JSONObject(view.told.first().second)
    }

    private fun showing(
        comes: Boolean = true,
        inUse: Boolean = true,
        before: ScriptedWeb.() -> Unit = {},
        does: suspend TestScope.(Showing) -> Unit,
    ) = started { app ->
        val host = ScriptedUiHost(one)
        app.follows(host)
        if (comes) host.comes()
        runCurrent()
        val shown = Shown.OnHost(Bridged.host("Studio"), host.link, ScriptedLink())
        val bridge = madeUpBridge(StandardTestDispatcher(testScheduler))
        val web = ScriptedWeb().apply(before)
        val used = MutableStateFlow(inUse)
        val shows = PageOnScreen(HostPage(shown, app.ui, bridge), web, used, testTimeSource)
        val job = backgroundScope.launch { shows.run(RuntimeEnvironment.getApplication()) }
        runCurrent()
        does(Showing(host, web, used, shows, job, app.ui))
    }

    private companion object {
        val LONGEST = PageOnScreen.LONGEST
        const val LATE = "/assets/part-0.js"
        const val TOO_NEW = """{"type":"hello","speaks":[9]}"""
        val DARK = checkNotNull(PageLook.of("dark, with roses", "#1a1420"))
    }
}
