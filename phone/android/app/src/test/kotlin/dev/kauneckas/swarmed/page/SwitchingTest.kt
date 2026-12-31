package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.MadeUpWatch
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.hours

/** What becomes of a host's page while the app shows another host, and once it shows it again. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class SwitchingTest {
    @get:Rule
    val temporary = TemporaryFolder()

    /** One host that the phone is paired with, which is there and hands out its page. */
    private class There(
        val number: Byte,
        val ui: MadeUpUi = MadeUpUi("one"),
    ) {
        val asks =
            ScriptedLink().apply {
                answers = { request ->
                    when (val what = request.what) {
                        is Request.What.File -> Asked.Answered(ui.answers(what.path))
                        else -> said("null")
                    }
                }
            }
        var profile = "profile $number"
        var pairing = 1L

        fun known(stands: Stands = Stands.Paired) =
            KnownHost(
                HostId(ByteArray(32) { number }),
                "Host $number",
                HostColour.Blue,
                stands,
                profile,
                pairing,
            )
    }

    /** The app on a phone that is paired with all of [there], and its screens as they do it. */
    private inner class App(
        private val test: TestScope,
        val there: List<There>,
    ) {
        val hosts = ScriptedHosts().apply { there.forEach { knows(it.known()) } }
        val web = ScriptedWeb()
        val watch = MadeUpWatch(test.backgroundScope)
        private val beside = StandardTestDispatcher(test.testScheduler)
        private val files = MadeUpFiles()
        val pages =
            HostPages(
                hosts,
                files.inside(temporary.root, beside),
                web,
                madeUpBridge(beside, watch.network),
                watch.watch,
                test.backgroundScope,
            )
        private val views = mutableMapOf<HostPage, Pair<PageOnScreen, Job>>()

        /** Runs once, right after a page has heard that it may be opened. */
        var asOneMayOpen: (() -> Unit)? = null

        private val inUse =
            watch.inUse.onCompletion {
                asOneMayOpen?.also { asOneMayOpen = null }?.invoke()
            }

        val shown get() = checkNotNull(pages.alive.value.shown)
        val waits get() =
            pages.alive.value.all
                .filter { it !== pages.alive.value.shown }

        init {
            test.backgroundScope.launch { pages.alive.collect(::showsAll) }
            test.runCurrent()
        }

        private fun showsAll(alive: HostPages.Alive) {
            (views.keys - alive.all.toSet()).forEach { views.remove(it)?.second?.cancel() }
            for (page in alive.all) {
                val (view, _) =
                    views.getOrPut(page) {
                        val view = PageOnScreen(page, web, inUse)
                        val screen = RuntimeEnvironment.getApplication()
                        view to test.backgroundScope.launch { view.run(screen) }
                    }
                view.isAt(if (page === alive.shown) Place.Behind else Place.Waits)
            }
        }

        /** The WebView that this host's page is in, or was last. */
        fun view(of: There): ScriptedView = web.opened.last { it.profile == of.profile }

        fun shows(
            host: There,
            link: Standing? = host.ui.up,
        ) {
            hosts.shows(Shown.OnHost(host.known(), MutableStateFlow(link), host.asks))
            test.runCurrent()
        }

        /** The same, and the page has drawn and the user has it before them. */
        fun sees(host: There): HostPage {
            shows(host)
            if (view(host).drew.value == 0) view(host).draws()
            test.runCurrent()
            assertTrue(shown.sight.value.isPage)
            views.getValue(shown).first.isAt(Place.Seen)
            return shown
        }

        /** The page of [host] has the app keep this [text]. */
        fun types(
            host: There,
            text: String,
        ) {
            view(host).says(ScriptedPage.DRAFTS)
            view(host).says(ScriptedPage.draft(MESSAGE, text))
            test.runCurrent()
        }

        /** What the page of [host] was given with the app's first word to it. */
        fun given(host: There): String? {
            val hello = JSONObject(view(host).told.first { "hello" in it.second }.second)
            val drafts = hello.optJSONArray("drafts") ?: return null
            return drafts.getJSONObject(0).getString("text")
        }

        /** The same as the disk has it now. */
        fun typed(host: There): String? = files.typed(temporary.root, host.known())[MESSAGE]

        /** Android ends the activity, and all that is on it. */
        fun leaves() {
            views.values.forEach { (_, runs) -> runs.cancel() }
            views.clear()
            test.runCurrent()
        }

        fun ends(view: ScriptedView) {
            view.gone.value = true
            test.runCurrent()
        }
    }

    private fun with(
        count: Int = 3,
        does: suspend TestScope.(App) -> Unit,
    ) = runTest { does(App(this, List(count) { There((it + 1).toByte()) })) }

    @Test
    fun `the page before waits in its WebView, and is there again over the new link`() =
        with { app ->
            val (studio, den) = app.there
            val page = app.sees(studio)
            val view = app.view(studio)
            app.sees(den)
            assertEquals(listOf(page), app.waits)
            assertEquals(Place.Waits, view.place)
            assertFalse(view.isClosed)

            app.shows(studio)
            assertSame(page, app.shown)
            assertEquals(2, app.web.opened.size)
            assertTrue("at once, whatever becomes of the link", page.sight.value.isPage)
            assertEquals(Place.Behind, view.place)
            view.says(
                """{"type":"ask","id":1,"method":"GET","path":"/api","headers":{},"pieces":0}""",
            )
            runCurrent()
            assertEquals(
                Request.What.Listing,
                studio.asks.asked
                    .last()
                    .what,
            )
            assertEquals(Place.Waits, app.view(den).place)
        }

    @Test
    fun `a page that has to wait just as it may be opened gets its WebView once it is shown`() =
        with { app ->
            val (studio, den) = app.there
            app.watch.inUse.value = false
            app.shows(studio)
            val page = app.shown
            // The first time only WebView is asked whether it will do.
            app.asOneMayOpen = { app.asOneMayOpen = page::goesAway }
            app.watch.inUse.value = true
            runCurrent()
            assertNull("it did come to that", app.asOneMayOpen)
            app.sees(den)
            assertEquals(listOf(page), app.waits)
            assertEquals(listOf(den.profile), app.web.opened.map { it.profile })
            app.sees(studio)
            assertEquals(listOf(den, studio).map { it.profile }, app.web.opened.map { it.profile })
        }

    @Test
    fun `for a page that waits nothing is asked, tried or looked up, whatever it says`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.sees(den)
            val view = app.view(studio)
            val before = studio.asks.asked.size
            view.told.clear()
            app.hosts.log.clear()
            val asks =
                listOf(
                    "GET" to "/api",
                    "GET" to "/api/events",
                    "POST" to "/api/call/session_events",
                )
            for ((at, ask) in asks.withIndex()) {
                val (method, path) = ask
                view.says(
                    """{"type":"ask","id":${at + 1},"method":"$method","path":"$path",""" +
                        """"headers":{},"pieces":0}""",
                )
            }
            view.says("""{"type":"try"}""")
            view.says("""{"type":"own-screen"}""")
            advanceTimeBy(1.hours)
            runCurrent()
            assertEquals(before, studio.asks.asked.size)
            assertEquals(emptyList<String>(), app.hosts.log)
            assertFalse(app.pages.ownScreen.isOpen.value)
            assertEquals("the events alone wait", 2, view.told.size)
        }

    /** The screens hear of it a frame later, and either of the two first. */
    @Test
    fun `what a page says for the user counts only while its host is shown and they see it`() =
        with { app ->
            val (studio, den) = app.there
            val before = app.sees(studio)
            app.shows(den)
            val now = app.shown
            app.view(den).draws()
            for ((goesFirst, isSeen) in listOf(true to false, false to true)) {
                before.isSeen = !goesFirst
                now.isSeen = isSeen
                for (host in listOf(studio, den)) {
                    app.pages.ownScreen.closes()
                    app.hosts.log.clear()
                    app.view(host).says("""{"type":"own-screen"}""")
                    app.view(host).says("""{"type":"try"}""")
                    advanceTimeBy(1.hours)
                    runCurrent()
                    val counts = host === den && isSeen
                    assertEquals("$goesFirst", counts, app.pages.ownScreen.isOpen.value)
                    assertEquals("$goesFirst", if (counts) 1 else 0, app.hosts.log.size)
                }
            }
        }

    @Test
    fun `the page that waits hears that its link is gone, and the other hears nothing of that`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            val view = app.view(studio)
            view.told.clear()
            app.sees(den)
            assertEquals(listOf(AppSays.DOWN), view.told.map { it.second })
            assertTrue(app.view(den).told.none { it.second == AppSays.DOWN })
        }

    @Test
    fun `a third host takes the place of the one that was shown longest ago`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.sees(studio)
            app.sees(den)
            app.sees(studio)
            app.sees(attic)
            assertEquals(listOf(studio.known().id), app.waits.map { it.id })
            assertTrue(app.view(den).isClosed)
            assertEquals(1, app.web.opened.count { it.isClosed })
        }

    /** To move a WebView on the screen takes it out of the window for a moment. */
    @Test
    fun `the pages keep their order as another is shown`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.sees(studio)
            app.sees(den)
            val both = app.pages.alive.value.all
            app.sees(studio)
            assertEquals(both, app.pages.alive.value.all)
            app.sees(attic)
            assertSame(
                both.first(),
                app.pages.alive.value.all
                    .first(),
            )
        }

    @Test
    fun `without a host to be shown the last page waits`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            val page = app.sees(den)
            app.hosts.shown.value = Shown.KeyUnreadable(app.there[2].known())
            runCurrent()
            assertNull(app.pages.alive.value.shown)
            assertEquals(listOf(page), app.waits)
            assertSame(page, app.sees(den))
        }

    @Test
    fun `a page that ended while it waited is said to be opened anew, until the user knows`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.sees(den)
            repeat(3) { app.ends(app.view(studio)) }
            assertEquals("it gets no other while it waits", 2, app.web.opened.size)
            assertFalse("the shown one stays", app.view(den).isClosed)
            assertNull(app.pages.openedAnew.value)

            app.sees(studio)
            assertEquals(studio.known().id, app.pages.openedAnew.value)
            assertEquals(3, app.web.opened.size)
            app.pages.knowsOpenedAnew()
            assertNull(app.pages.openedAnew.value)
            app.sees(den)
            app.sees(studio)
            assertNull("once", app.pages.openedAnew.value)
        }

    @Test
    fun `and so is one whose place another took, until yet another host is shown`() =
        with { app ->
            val (studio, den, attic) = app.there
            val page = app.sees(studio)
            app.sees(den)
            app.sees(attic)
            assertNull(app.pages.openedAnew.value)
            assertNotSame(page, app.sees(studio))
            assertEquals(studio.known().id, app.pages.openedAnew.value)
            app.sees(attic)
            assertNull(app.pages.openedAnew.value)
            app.sees(studio)
            assertNull(app.pages.openedAnew.value)
        }

    @Test
    fun `nobody is told of a page that they never saw, or that they were on as it ended`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.sees(studio)
            assertNull("the start of the app", app.pages.openedAnew.value)
            app.ends(app.view(studio))
            app.sees(studio)
            assertNull("they saw it themselves", app.pages.openedAnew.value)
            app.shows(den, link = null)
            app.sees(attic)
            app.sees(studio)
            app.pages.knowsOpenedAnew()
            app.sees(den)
            assertNull("nobody was ever on it", app.pages.openedAnew.value)
        }

    @Test
    fun `where the page has the app keep what is typed it is back, and nothing is said of it`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.sees(studio)
            app.types(studio, "roses")
            app.sees(den)
            app.ends(app.view(studio))
            app.sees(studio)
            assertNull("it ended as it waited", app.pages.openedAnew.value)
            assertEquals("roses", app.given(studio))
            app.types(studio, "roses and")
            app.sees(den)
            app.sees(attic)
            app.sees(studio)
            assertNull("another took its place", app.pages.openedAnew.value)
            assertEquals("roses and", app.given(studio))
            assertEquals(5, app.web.opened.size)

            // This one has not said that it has the app keep anything, as one of an older host.
            app.sees(den)
            app.sees(attic)
            app.sees(studio)
            assertEquals(studio.known().id, app.pages.openedAnew.value)
        }

    @Test
    fun `each host has what was typed on its own page, in a file that goes with that host`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.types(studio, "roses")
            app.sees(den)
            assertNull(app.given(den))
            app.types(den, "a hedge")
            app.types(studio, "roses, said as it waits")
            assertEquals("roses, said as it waits", app.typed(studio))
            assertEquals("a hedge", app.typed(den))

            app.hosts.all.value = listOf(den.known())
            runCurrent()
            assertNull(app.typed(studio))
            assertEquals("a hedge", app.typed(den))
        }

    @Test
    fun `the last word is written as another host is shown, and as the app leaves the front`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.types(studio, "r")
            app.types(studio, "roses")
            assertEquals("somebody types", "r", app.typed(studio))
            app.watch.inUse.value = false
            runCurrent()
            assertEquals("roses", app.typed(studio))
            app.types(studio, "roses and")
            assertEquals("at once from then on", "roses and", app.typed(studio))

            app.watch.inUse.value = true
            runCurrent()
            app.types(studio, "roses and tulips")
            assertEquals("roses and", app.typed(studio))
            app.shows(den)
            assertEquals("roses and tulips", app.typed(studio))
            app.types(studio, "roses alone")
            assertEquals("roses alone", app.typed(studio))
        }

    /** Else the third end would have the app give the page up, as one that ends by itself. */
    @Test
    fun `that pages end while they wait is not held against them`() =
        with { app ->
            val (studio, den) = app.there
            repeat(5) {
                app.sees(studio)
                app.sees(den)
                app.ends(app.view(studio))
            }
            assertTrue(
                app
                    .sees(studio)
                    .sight.value.isPage,
            )
            assertFalse(app.view(studio).isClosed)
        }

    @Test
    fun `the app's own screen opens over whichever host, and stays as another is shown`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(den)
            app.sees(studio)
            app.view(studio).says("""{"type":"own-screen"}""")
            runCurrent()
            assertTrue(app.pages.ownScreen.isOpen.value)
            assertFalse(app.shown.sight.value.isPage)
            assertTrue(app.shown.sight.value.leadsBack)

            app.shows(den)
            assertTrue("as after an unpairing", app.pages.ownScreen.isOpen.value)
            assertFalse(app.shown.sight.value.isPage)
            app.pages.ownScreen.closes()
            runCurrent()
            assertTrue(app.shown.sight.value.isPage)
            app.pages.ownScreen.opens()
            runCurrent()
            assertFalse("the app opens it too", app.shown.sight.value.isPage)
        }

    @Test
    fun `a finished pairing closes the app's own screen, with a new host and with one there was`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            for (host in listOf(den.apply { pairing = 7 }, There(9))) {
                app.pages.ownScreen.opens()
                app.hosts.knows(app.there[2].known().copy(name = "Attic"))
                runCurrent()
                assertTrue("a new name is none", app.pages.ownScreen.isOpen.value)
                app.shows(host)
                assertFalse(app.pages.ownScreen.isOpen.value)
            }
        }

    @Test
    fun `a host that is shown again without having had a link has its ten seconds anew`() =
        with { app ->
            val (studio, den) = app.there
            app.shows(studio, link = null)
            advanceTimeBy(1.hours)
            runCurrent()
            assertTrue(app.shown.sight.value.saysWhy)
            app.sees(den)
            app.shows(studio, link = null)
            assertFalse(app.shown.sight.value.saysWhy)
            advanceTimeBy(HostPage.LONGEST)
            runCurrent()
            assertTrue(app.shown.sight.value.saysWhy)
        }

    @Test
    fun `a host that is not shown is forgotten with its page, and the shown one stays`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.web.profiles[studio.profile] = "a draft"
            val page = app.sees(den)
            app.web.profiles[den.profile] = "another"
            assertTrue(studio.folder().isDirectory)

            app.hosts.all.value = listOf(den.known())
            runCurrent()
            assertTrue(app.view(studio).isClosed)
            assertEquals(emptyList<HostPage>(), app.waits)
            assertEquals("", app.web.profiles[studio.profile])
            assertFalse(studio.folder().exists())
            assertSame(page, app.shown)
            assertFalse(app.view(den).isClosed)
            assertEquals("another", app.web.profiles[den.profile])
            assertTrue(den.folder().isDirectory)
        }

    /** Of a forgetting the app hears first, and only then that another host is shown, or none. */
    @Test
    fun `nothing is written for a host any more that is forgotten while its files are fetched`() =
        with { app ->
            val (studio) = app.there
            val comes = CompletableDeferred<Unit>()
            val answers = studio.asks.answers
            studio.asks.answers = { request ->
                comes.await()
                answers(request)
            }
            app.shows(studio)
            app.hosts.all.value = emptyList()
            runCurrent()
            comes.complete(Unit)
            runCurrent()
            assertFalse(studio.folder().exists())
        }

    @Test
    fun `so is one without a page, whether another took its place or it was never shown`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.web.profiles["profile 4"] = "from before the start"
            val never = There(4)
            app.hosts.knows(never.known())
            never.folder().mkdirs()
            for (host in listOf(studio, den, attic)) app.sees(host)
            app.web.profiles[studio.profile] = "a draft"

            app.hosts.knows(studio.known(Stands.NotPaired))
            app.hosts.knows(never.known(Stands.NotPaired))
            runCurrent()
            for (host in listOf(studio, never)) {
                assertEquals("", app.web.profiles[host.profile])
                assertFalse(host.folder().exists())
            }
            assertEquals(2, app.pages.alive.value.all.size)

            studio.profile = "profile 1 anew"
            studio.pairing = 2
            app.sees(studio)
            assertNull("what is forgotten is not missed", app.pages.openedAnew.value)
        }

    @Test
    fun `with a host that is forgotten its renderer ends, shown or not, and no other host's`() =
        with { app ->
            val (studio, den, attic) = app.there
            for (host in listOf(attic, studio, den)) app.sees(host)
            val (waits, shown) = app.view(studio) to app.view(den)
            app.hosts.knows(studio.known(Stands.NotPaired))
            runCurrent()
            assertTrue(waits.isClosed)
            assertFalse(waits.hasRenderer)
            assertFalse(shown.isClosed)
            assertTrue(shown.hasRenderer)

            app.hosts.knows(den.known(Stands.NotPaired))
            runCurrent()
            assertTrue(shown.isClosed)
            assertFalse(shown.hasRenderer)

            // Another took its place before, so that there is no WebView to end it by.
            app.hosts.knows(attic.known(Stands.NotPaired))
            runCurrent()
            assertTrue(app.view(attic).hasRenderer)
            assertEquals("none is made for that", 3, app.web.opened.size)
            assertNull(app.pages.openedAnew.value)
        }

    /** The next WebView of the same host has the same one. */
    @Test
    fun `a page that closes for any other reason leaves its renderer to WebView`() =
        with { app ->
            val (studio, den, attic) = app.there
            app.sees(studio)
            val replaced = app.view(studio)
            app.ends(replaced)
            for (host in listOf(studio, den, attic)) app.sees(host)
            app.leaves()
            assertEquals(4, app.web.opened.size)
            assertTrue(app.web.opened.all { it.isClosed && it.hasRenderer })
        }

    @Test
    fun `one that was paired anew at once has nothing of what was there before`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.sees(den)
            val before = app.view(studio)
            app.web.profiles[studio.profile] = "a draft"
            studio.profile = "profile 1 anew"
            studio.pairing = 2
            app.sees(studio)
            assertTrue(before.isClosed)
            assertFalse(before.hasRenderer)
            assertTrue(app.view(studio).hasRenderer)
            assertEquals("", app.web.profiles[before.profile])
            assertEquals("", app.web.profiles[studio.profile])
            assertNull(app.pages.openedAnew.value)
        }

    @Test
    fun `what is said of a host that is forgotten goes with it`() =
        with { app ->
            val (studio, den) = app.there
            app.sees(studio)
            app.sees(den)
            app.ends(app.view(studio))
            app.sees(studio)
            assertEquals(studio.known().id, app.pages.openedAnew.value)
            app.hosts.shows(
                Shown.OnHost(studio.known(Stands.NotPaired), MutableStateFlow(null)),
            )
            runCurrent()
            assertNull(app.pages.openedAnew.value)
            assertNull(app.pages.alive.value.shown)
            assertEquals(listOf(den.known().id), app.waits.map { it.id })
        }

    private fun There.folder() = File(temporary.root, PageFiles.nameOf(known().id))

    private companion object {
        const val MESSAGE = "1/message/12"
    }
}
