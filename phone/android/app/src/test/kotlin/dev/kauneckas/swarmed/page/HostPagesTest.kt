package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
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

    @Test
    fun `it is to be seen from the first link on, for as long as the phone tries`() {
        val lost =
            listOf(
                null,
                Standing.Stopped,
                Standing.Reaching(null),
                Standing.Reaching(ReachFailed.NotReached(Unreached.Phone)),
                Standing.Reaching(ReachFailed.NotPaired),
            )
        for (standing in lost) {
            assertFalse("$standing", standing.showsPage(before = false))
            assertTrue("$standing", standing.showsPage(before = true))
        }
        val ended =
            listOf(
                Standing.Over(ReachFailed.NotPaired),
                Standing.Over(ReachFailed.TryAgain),
                Standing.Over(ReachFailed.VersionsDoNotFit(Side.App, "0.9.1")),
                Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.9.1")),
                Broke("link.rs"),
            )
        for (before in listOf(false, true)) {
            for (standing in ended) assertFalse("$standing", standing.showsPage(before))
            assertTrue(UP.showsPage(before))
        }
    }

    @Test
    fun `the page of a host comes with the link, and stays when that is lost`() =
        with { pages ->
            shows("Studio", 1)
            assertNull(pages.shown.value)
            now(UP)
            val page = checkNotNull(pages.shown.value)
            now(Standing.Reaching(ReachFailed.NotReached(Unreached.Phone)))
            assertSame(page, pages.shown.value)
            now(UP)
            assertSame(page, pages.shown.value)
            now(Standing.Over(ReachFailed.NotPaired))
            assertNull(pages.shown.value)
            now(Standing.Reaching(null))
            assertNull(pages.shown.value)
        }

    @Test
    fun `a host that is called otherwise has the same page, and hears it`() =
        with { pages ->
            shows("Studio", 1)
            now(UP)
            val page = checkNotNull(pages.shown.value)
            shows("Office", 1)
            assertSame(page, pages.shown.value)
            assertEquals("Office", page.host.value.host.name)
        }

    @Test
    fun `another host has a page of its own, which waits for its own link`() =
        with { pages ->
            shows("Studio", 1)
            now(UP)
            val page = pages.shown.value
            link.value = null
            shows("Office", 2)
            assertNull(pages.shown.value)
            now(UP)
            assertNotNull(pages.shown.value)
            assertNotSame(page, pages.shown.value)
            hosts.shown.value = Shown.Nobody
            runCurrent()
            assertNull(pages.shown.value)
        }

    @Test
    fun `its files are fetched over the link that there is`() =
        with { pages ->
            asks.answers = { request ->
                Asked.Answered(one.answers((request.what as Request.What.File).path))
            }
            shows("Studio", 1)
            now(one.up)
            val page = checkNotNull(pages.shown.value)
            assertEquals(Latest.Whole, page.ui.latest.value)
            page.ui.open()?.assertAllOf(one)
        }

    @Test
    fun `the files of a host that the app has no more go at its start, and those of others stay`() {
        val stays = HostId(ByteArray(32) { 1 })
        val folders =
            listOf(stays, HostId(ByteArray(32) { 2 })).map {
                File(temporary.root, PageFiles.nameOf(it)).apply { mkdirs() }
            }
        hosts.all += stays
        with { _ -> assertEquals(listOf(true, false), folders.map { it.exists() }) }
    }

    @Test
    fun `the profiles of forgotten hosts go at the start before any page, then their names`() {
        web.profiles += mapOf("old" to "a draft", "older" to "")
        hosts.left += listOf("old", "older", "gone since")
        shownBefore("Studio")
        with { pages ->
            assertEquals(emptyMap<String, String>(), web.profiles)
            assertEquals(emptySet<String>(), hosts.left)
            now(UP)
            assertNotNull(pages.shown.value)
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
    ) {
        val host =
            KnownHost(HostId(ByteArray(32) { id }), name, HostColour.Blue, Stands.Paired)
        hosts.shown.value = Shown.OnHost(host, link, asks)
        runCurrent()
    }

    private fun TestScope.now(standing: Standing) {
        link.value = standing
        runCurrent()
    }

    private fun with(does: suspend TestScope.(HostPages) -> Unit) =
        runTest {
            val dispatcher = StandardTestDispatcher(testScheduler)
            val files = PageFiles(temporary.root, dispatcher)
            val bridge = Bridge("0.1.0", dispatcher)
            val pages = HostPages(hosts, files, web, bridge, backgroundScope)
            runCurrent()
            does(pages)
        }
}
