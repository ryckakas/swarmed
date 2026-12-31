package dev.kauneckas.swarmed.page

import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MadeUpWatch
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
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
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** Whose page the app shows, and from when to when. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class HostPagesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val one = MadeUpUi("one")
    private val hosts = ScriptedHosts()
    private val link = MutableStateFlow<Standing?>(null)
    private val asks = ScriptedLink()
    private val web = ScriptedWeb()

    private val offline = Network.None
    private val silent = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))

    @Test
    fun `without a kept page the app's own screen is there until the link is up`() =
        with { app ->
            shows("Studio", 1)
            assertEquals(Seen(OWN, isLoaded = false), app.sees())
            now(silent)
            passes(1.minutes)
            assertEquals(Seen(OWN, isLoaded = false), app.sees())
            now(UP)
            assertEquals(Seen(PAGE), app.sees())
            now(silent)
            assertEquals("for good", Seen(PAGE), app.sees())
        }

    @Test
    fun `a kept page is there at once, and after ten seconds without a link the app says why`() =
        withKeptPage { app ->
            assertEquals(Seen(PAGE), app.sees())
            now(silent)
            passes(9.seconds)
            assertEquals(Seen(PAGE), app.sees())
            assertFalse(app.page.sight.value.saysWhy)
            passes(2.seconds)
            assertEquals(Seen(OWN), app.sees())
            assertTrue(app.page.sight.value.saysWhy)
            passes(1.hours)
            now(Standing.Reaching(null))
            assertEquals(Seen(OWN), app.sees())
            now(UP)
            assertEquals(Seen(PAGE), app.sees())
            passes(1.hours)
            now(silent)
            assertEquals(Seen(PAGE), app.sees())
        }

    @Test
    fun `the time that the user is not in the app does not count`() =
        withKeptPage { app ->
            repeat(3) {
                passes(3.seconds)
                app.watch.inUse.value = false
                passes(1.hours)
                app.watch.inUse.value = true
                assertEquals(Seen(PAGE), app.sees())
            }
            passes(3.seconds)
            assertEquals(Seen(OWN), app.sees())
        }

    @Test
    fun `offline the app's own screen is there at once, also with a kept page`() =
        withKeptPage(offline) { app ->
            assertEquals(Seen(OWN), app.sees())
            app.watch.network.value = Network.There(2)
            now(silent)
            assertEquals("the page would come and may go again", Seen(OWN), app.sees())
            now(UP)
            app.watch.network.value = offline
            assertEquals(Seen(PAGE), app.sees())
        }

    @Test
    fun `the page is closed once the phone is not paired any more, and waits after other ends`() =
        with { app ->
            shows("Studio", 1)
            now(UP)
            now(Standing.Over(ReachFailed.VersionsDoNotFit(Side.App, "0.9.1", listOf(3u, 2u))))
            assertEquals(Seen(OWN), app.sees())
            now(UP)
            assertEquals(Seen(PAGE), app.sees())
            now(Standing.Over(ReachFailed.NotPaired))
            assertEquals(Seen(OWN, isLoaded = false), app.sees())
            hosts.shows(Shown.OnHost(ScriptedHosts.host("Studio", Stands.NotPaired), link))
            runCurrent()
            assertNull(app.pages.alive.value.shown)
        }

    @Test
    fun `the user goes to the app's own screen and back, whatever becomes of the link`() =
        with { app ->
            shows("Studio", 1)
            app.asksForOwn()
            assertEquals("no page asks before it is seen", Seen(OWN, false), app.sees())
            now(UP)
            val page = app.page
            app.asksForOwn()
            assertEquals(Seen(OWN, leadsBack = true), app.sees())
            now(silent)
            now(UP)
            shows("Office", 1)
            assertEquals(Seen(OWN, leadsBack = true), app.sees())
            app.pages.ownScreen.closes()
            assertEquals(Seen(PAGE), app.sees())
            assertSame(page, app.page)
        }

    @Test
    fun `whoever pairs anew is done with the app's own screen`() =
        with { app ->
            shows("Studio", 1)
            now(UP)
            app.asksForOwn()
            assertEquals(Seen(OWN, leadsBack = true), app.sees())
            shows("Studio", 1, pairing = 2)
            assertEquals(Seen(PAGE), app.sees())
        }

    @Test
    fun `a host that is called otherwise has the same page, and hears it`() =
        with { app ->
            shows("Studio", 1)
            now(UP)
            val page = app.page
            shows("Office", 1)
            assertSame(page, app.page)
            assertEquals("Office", page.host.value.host.name)
        }

    @Test
    fun `another host has a page of its own, which waits for its own link`() =
        with { app ->
            shows("Studio", 1)
            now(UP)
            val page = app.page
            link.value = null
            shows("Office", 2)
            assertEquals(Seen(OWN, isLoaded = false), app.sees())
            now(UP)
            assertEquals(Seen(PAGE), app.sees())
            assertNotSame(page, app.page)
            hosts.shown.value = Shown.Nobody
            runCurrent()
            assertNull(app.pages.alive.value.shown)
        }

    @Test
    fun `its files are fetched over the link that there is`() =
        with { app ->
            fetches()
            assertEquals(Latest.Whole, app.page.ui.latest.value)
            app.page.ui
                .open()
                ?.assertAllOf(one)
        }

    @Test
    fun `the files of a host that the app has no more go at its start, and those of others stay`() {
        val stays = HostId(ByteArray(32) { 1 })
        val folders =
            listOf(stays, HostId(ByteArray(32) { 2 })).map {
                File(temporary.root, PageFiles.nameOf(it)).apply { mkdirs() }
            }
        hosts.inUse = null
        with { _ -> assertEquals("nobody knows", listOf(true, true), folders.map { it.exists() }) }
        hosts.inUse = setOf(PageFiles.nameOf(stays))
        with { _ -> assertEquals(listOf(true, false), folders.map { it.exists() }) }
    }

    @Test
    fun `what was typed long ago goes at the start, whichever host it is for`() {
        val day = 24L * 60 * 60 * 1_000
        val folder = File(temporary.root, PageFiles.nameOf(HostId(ByteArray(32) { 1 })))
        hosts.inUse = setOf(folder.name)
        val (stays, goes) =
            listOf(89, 91).map { days ->
                folder.mkdirs()
                File(folder, "drafts-$days").apply {
                    writeText("a")
                    setLastModified(System.currentTimeMillis() - days * day)
                }
            }
        with { _ -> assertEquals(listOf(true, false), listOf(stays, goes).map { it.exists() }) }
    }

    @Test
    fun `a press on Try again on the page tries as the app's own button does, one at a time`() =
        with { app ->
            fetches()
            val loads = app.page.loads()
            val presses = {
                loads.hears("""{"type":"try"}""", "its way") {}
                runCurrent()
                hosts.log.size
            }
            hosts.triedAgain = CompletableDeferred()
            app.page.isSeen = true
            loads.root()
            loads.hears(ScriptedView.HELLO, "its way") {}
            now(silent)
            assertEquals(1, presses())
            passes(1.minutes)
            assertEquals("the first goes on", 1, presses())
            hosts.triedAgain.complete(Unit)
            passes(0.5.seconds)
            assertEquals("each takes a moment", 1, presses())
            passes(1.seconds)
            assertEquals(2, presses())
            assertEquals(listOf("try again", "try again"), hosts.log)

            passes(2.seconds)
            app.page.isSeen = false
            assertEquals("nobody sees it", 2, presses())
        }

    @Test
    fun `the profiles of forgotten hosts go at the start before any page, then their names`() {
        web.profiles += mapOf("old" to "a draft", "older" to "")
        hosts.left += listOf("old", "older", "gone since")
        shownBefore("Studio")
        with { app ->
            assertEquals(emptyMap<String, String>(), web.profiles)
            assertEquals(emptySet<String>(), hosts.left)
            now(UP)
            assertEquals(Seen(PAGE), app.sees())
        }
    }

    @Test
    fun `an app that starts without a screen makes no page before the user comes`() {
        withKeptPage(comes = Comes.Not) { app ->
            passes(1.hours)
            assertEquals(emptyList<HostPage>(), app.pages.alive.value.all)
            assertFalse(web.isLoaded)
            app.watch.opens()
            assertEquals(Seen(PAGE), app.sees())
        }
    }

    @Test
    fun `behind the lock the page is there without WebView, and stays the one from then on`() {
        withKeptPage(comes = Comes.Locked) { app ->
            val page = app.page
            val before = asks.asked.size
            assertTrue("it has what the phone keeps", page.sight.value.isLoaded)
            passes(1.minutes)
            app.watch.hasNoScreen()
            passes(1.hours)
            app.watch.isInFront.value = true
            passes(1.minutes)
            assertEquals(listOf(page), app.pages.alive.value.all)
            assertFalse(web.isLoaded)
            assertEquals("nothing is asked of the host", before, asks.asked.size)
            app.watch.inUse.value = true
            assertEquals("no time ran for it", Seen(PAGE), app.sees())
            assertEquals(listOf(page), app.pages.alive.value.all)
        }
    }

    @Test
    fun `profiles that are left go as the app opens and not before, and then a page is made`() {
        hosts.left += "old"
        web.profiles["old"] = "a draft"
        shownBefore("Studio")
        with(comes = Comes.Locked) { app ->
            passes(1.minutes)
            assertFalse(web.isLoaded)
            assertNull(app.pages.alive.value.shown)
            val profiles = mutableListOf<Set<String>>()
            backgroundScope.launch {
                app.pages.alive.first { it.shown != null }
                profiles += web.profiles.keys.toSet()
            }
            hosts.left += "forgotten meanwhile"
            web.profiles["forgotten meanwhile"] = "a draft"
            app.watch.inUse.value = true
            runCurrent()
            assertEquals("as the page comes", listOf(emptySet<String>()), profiles)
            assertEquals(emptySet<String>(), hosts.left)
        }
    }

    /** By its last push. The page of the other is in a WebView by then, and waits for nothing. */
    @Test
    fun `the profile of a host forgotten behind the lock goes as the app opens, beside a page`() {
        val (studio, office) = listOf(1, 2).map { known(it.toByte()) }
        web.profiles += listOf(studio, office).associate { it.profile to "a draft" }
        hosts.knows(studio)
        hosts.knows(office)
        hosts.shown.value = Shown.OnHost(studio, link, asks)
        with(comes = Comes.Locked) { app ->
            assertEquals(studio.id, app.page.id)
            hosts.left += studio.profile
            hosts.knows(studio.copy(stands = Stands.NotPaired))
            val looks = CompletableDeferred<Unit>()
            hosts.looksForLeft = { looks.await() }
            runCurrent()
            assertFalse("neither deleted nor emptied", web.isLoaded)
            app.watch.inUse.value = true
            hosts.shows(Shown.OnHost(office, link, asks))
            runCurrent()
            assertEquals("it waits for nothing", office.id, app.page.id)
            web.open(ApplicationProvider.getApplicationContext(), office.profile, app.page.loads())
            looks.complete(Unit)
            runCurrent()
            assertEquals(mapOf(office.profile to "a draft"), web.profiles)
            assertEquals(emptySet<String>(), hosts.left)
        }
    }

    private fun known(id: Byte) =
        KnownHost(
            HostId(ByteArray(32) { id }),
            "Host $id",
            HostColour.Blue,
            Stands.Paired,
            "profile $id",
        )

    @Test
    fun `an app without a screen deletes files of forgotten hosts, and leaves WebView alone`() {
        val folder = File(temporary.root, PageFiles.nameOf(HostId(ByteArray(32) { 2 })))
        folder.mkdirs()
        hosts.left += "old"
        hosts.inUse = emptySet()
        with(comes = Comes.Not) { app ->
            passes(1.hours)
            assertFalse(folder.exists())
            assertFalse(web.isAskedToDelete)
            app.watch.opens()
            runCurrent()
            assertTrue(web.isAskedToDelete)
            assertEquals(emptySet<String>(), hosts.left)
        }
    }

    /** Which files are in use is looked at once. A host may be forgotten before that, and after. */
    @Test
    fun `whoever waits for the files of a forgotten host finds them gone, also at a start`() {
        val id = HostId(ByteArray(32) { 1 })
        val folder = File(temporary.root, PageFiles.nameOf(id))
        val host = KnownHost(id, "Studio", HostColour.Blue, Stands.Paired)
        for (isBefore in listOf(true, false)) {
            folder.mkdirs()
            hosts.knows(host)
            val looks = CompletableDeferred<Unit>()
            hosts.looked = { looks.await() }
            hosts.inUse = if (isBefore) emptySet() else setOf(folder.name)
            if (isBefore) hosts.knows(host.copy(stands = Stands.NotPaired))
            with(comes = Comes.Not) { app ->
                hosts.knows(host.copy(stands = Stands.NotPaired))
                val waits = launch { app.pages.forgottenGo() }
                runCurrent()
                assertTrue("$isBefore", folder.exists())
                assertFalse("$isBefore", waits.isCompleted)
                looks.complete(Unit)
                waits.join()
                assertFalse("$isBefore", folder.exists())
                assertFalse(web.isLoaded)
            }
        }
    }

    @Test
    fun `WebView is not loaded for profiles where there is none to delete`() {
        with { _ -> assertFalse(web.isAskedToDelete) }
    }

    private fun shownBefore(name: String) {
        hosts.shown.value =
            Shown.OnHost(
                KnownHost(HostId(ByteArray(32)), name, HostColour.Blue, Stands.Paired),
                link,
                asks,
            )
    }

    private fun TestScope.shows(
        name: String,
        id: Byte,
        pairing: Long = 1,
    ) {
        val host =
            KnownHost(
                id = HostId(ByteArray(32) { id }),
                name = name,
                colour = HostColour.Blue,
                stands = Stands.Paired,
                pairing = pairing,
            )
        hosts.shows(Shown.OnHost(host, link, asks))
        runCurrent()
    }

    private fun TestScope.now(standing: Standing) {
        link.value = standing
        runCurrent()
    }

    private fun TestScope.passes(time: Duration) {
        advanceTimeBy(time)
        runCurrent()
    }

    /** What the user is to see, and what of the page there is behind it. */
    private data class Seen(
        val what: String,
        val isLoaded: Boolean = true,
        val leadsBack: Boolean = false,
    )

    private class App(
        private val test: TestScope,
        val pages: HostPages,
        val watch: MadeUpWatch,
    ) {
        val page get() = checkNotNull(pages.alive.value.shown)

        /** The user asks for the app's own screen on the page, if it is the page that they see. */
        fun asksForOwn() {
            page.isSeen = page.sight.value.isPage
            page.leave()
            page.isSeen = false
        }

        fun sees(): Seen {
            test.runCurrent()
            val sight = page.sight.value
            return Seen(if (sight.isPage) PAGE else OWN, sight.isLoaded, sight.leadsBack)
        }
    }

    /** How the user comes to the app as it starts. */
    private enum class Comes { Not, Locked, Open }

    private fun with(
        network: Network = Network.There(1),
        comes: Comes = Comes.Open,
        does: suspend TestScope.(App) -> Unit,
    ) = runTest {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val files = MadeUpFiles().inside(temporary.root, dispatcher)
        val watch = MadeUpWatch(backgroundScope)
        watch.network.value = network
        watch.isInFront.value = comes != Comes.Not
        watch.inUse.value = comes == Comes.Open
        val bridge = madeUpBridge(dispatcher, watch.network)
        val pages = HostPages(hosts, files, web, bridge, watch.watch, backgroundScope)
        runCurrent()
        does(App(this, pages, watch))
    }

    /** The host is there, and the phone keeps all of its page. */
    private fun TestScope.fetches() {
        asks.answers = { request ->
            Asked.Answered(one.answers((request.what as Request.What.File).path))
        }
        shows("Studio", 1)
        now(one.up)
    }

    /** The next start of an app that has kept the page of its host, before any try has ended. */
    private fun withKeptPage(
        network: Network = Network.There(1),
        comes: Comes = Comes.Open,
        does: suspend TestScope.(App) -> Unit,
    ) {
        hosts.inUse = setOf(PageFiles.nameOf(HostId(ByteArray(32) { 1 })))
        with { fetches() }
        link.value = Standing.Reaching(null)
        with(network, comes, does)
    }

    private companion object {
        const val PAGE = "the page"
        const val OWN = "the app's own screen"
    }
}
