package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a notice opens in the page of its host, and what the pages say of the notices there are. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class NoticesAndPagesTest : StartsApp() {
    private fun ScriptedView.opened(): List<Long> =
        told
            .map { (_, text) -> JSONObject(text) }
            .filter { it["type"] == "open" }
            .map { it.getLong("session") }

    private fun ScriptedView.saysWaiting(vararg sessions: Long) =
        says("""{"type":"waiting","sessions":${sessions.toList()}}""")

    /** The app with two hosts, of which the Mac is shown and the page of the Studio waits. */
    private suspend fun TestScope.two(): Running {
        val app = paired()
        app.pairs(mac, "Mac")
        app.comes()
        app.draws()
        return app
    }

    @Test
    fun `the page that is shown opens a session at once, and the app's own screen closes`() =
        runTest {
            val app = paired()
            app.pages.ownScreen.opens()
            app.pages.opens(studio.id(), 12)
            assertFalse(app.pages.ownScreen.isOpen.value)
            runCurrent()
            assertEquals(listOf(12L), app.view.opened())
            app.says(Standing.Reaching(null))
            app.comes()
            assertEquals("once", listOf(12L), app.view.opened())
        }

    @Test
    fun `a page that is not there yet opens it as soon as it has said hello`() =
        runTest {
            val before = paired()
            val app = start(before.phone)
            app.pages.opens(studio.id(), 9)
            app.pages.opens(studio.id(), 12)
            runCurrent()
            assertEquals(emptyList<Long>(), app.view.opened())
            app.view.draws()
            runCurrent()
            assertEquals("the last one alone", listOf(12L), app.view.opened())
        }

    @Test
    fun `the app's screen closes over no other host's page`() =
        runTest {
            val app = two()
            app.pages.ownScreen.opens()
            val seen = mutableListOf<HostPage?>()
            val macs = app.pages.alive.value.shown
            backgroundScope.launch {
                app.pages.ownScreen.isOpen.collect {
                    if (!it) seen += app.pages.alive.value.shown
                }
            }
            runCurrent()
            app.hosts.show(studio.id())
            app.pages.opens(studio.id(), 12)
            runCurrent()
            assertNotSame(macs, seen.single())
            assertEquals(listOf(12L), app.view.opened())
            assertTrue(app.web.opened.none { it !== app.view && it.opened().isNotEmpty() })
        }

    @Test
    fun `another host that is shown before the page lives takes the place of the session`() =
        runTest {
            val before = two()
            val app = start(before.phone)
            app.hosts.show(studio.id())
            app.pages.opens(studio.id(), 12)
            runCurrent()
            app.hosts.show(mac.id())
            runCurrent()
            app.view.draws()
            app.hosts.show(studio.id())
            runCurrent()
            app.view.draws()
            runCurrent()
            assertEquals(emptyList<Long>(), app.web.opened.flatMap { it.opened() })
        }

    @Test
    fun `a host that is not shown opens nothing, and the app's screen stays`() =
        runTest {
            val app = two()
            app.pages.ownScreen.opens()
            app.pages.opens(studio.id(), 12)
            runCurrent()
            assertTrue(app.pages.ownScreen.isOpen.value)
            app.hosts.show(studio.id())
            runCurrent()
            assertEquals(emptyList<Long>(), app.web.opened.flatMap { it.opened() })
        }

    @Test
    fun `a host that does not know the phone any more has no page, and its own screen is seen`() =
        runTest {
            val app = paired()
            app.says(Standing.Over(ReachFailed.NotPaired))
            assertNull(app.pages.alive.value.shown)
            app.pages.ownScreen.opens()
            app.pages.opens(studio.id(), 12)
            assertFalse(app.pages.ownScreen.isOpen.value)
        }

    @Test
    fun `the page that is shown says what still waits, and the same once more is news`() =
        runTest {
            val app = paired()
            assertNull(app.pages.waits.value)
            val heard = mutableListOf<StillWaits?>()
            backgroundScope.launch { app.pages.waits.collect(heard::add) }
            repeat(2) {
                app.view.saysWaiting(12, 15)
                runCurrent()
            }
            app.view.saysWaiting()
            runCurrent()
            val said = heard.filterNotNull()
            val both = setOf(12L, 15L)
            assertEquals(listOf(both, both, emptySet()), said.map { it.sessions })
            assertEquals(setOf(studio.id()), said.map { it.host }.toSet())
            assertNotEquals("[12, 15]", said.first().toString())
        }

    @Test
    fun `a page that waits or whose host is forgotten says nothing of notices`() =
        runTest {
            val app = two()
            val waits = app.web.opened.first()
            waits.saysWaiting(12)
            runCurrent()
            assertNull(app.pages.waits.value)
            val macs = app.view
            macs.saysWaiting(7)
            runCurrent()
            val last = app.pages.waits.value
            assertEquals(mac.id(), last?.host)
            app.says(Standing.Over(ReachFailed.NotPaired))
            macs.saysWaiting(8)
            runCurrent()
            assertEquals(last, app.pages.waits.value)
        }
}
