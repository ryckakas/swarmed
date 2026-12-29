package dev.kauneckas.swarmed

import android.app.Application
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.list.HostList
import dev.kauneckas.swarmed.list.Unpairing
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.minutes

/** The list over the hosts and the pages of the app itself: from one to another, and what is left. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class HostListTest : StartsApp() {
    private suspend fun TestScope.two(): Running {
        val app = paired()
        app.pairs(mac, "Mac")
        app.comes()
        app.draws()
        return app
    }

    private fun TestScope.list(app: Running): HostList {
        val screen = StandardTestDispatcher(testScheduler)
        val list =
            HostList(
                app.hosts,
                app.pages,
                CoroutineScope(backgroundScope.coroutineContext + screen),
                fit = { Fit.Fits },
            )
        list.open()
        runCurrent()
        return list
    }

    private val HostPages.host: HostId? get() = alive.value.shown?.id

    /** The host whose page was there each time that the list closed. */
    private fun TestScope.closings(app: Running): List<HostId?> {
        val seen = mutableListOf<HostId?>()
        backgroundScope.launch {
            app.pages.ownScreen.isOpen
                .drop(1)
                .collect { if (!it) seen += app.pages.host }
        }
        runCurrent()
        return seen
    }

    @Test
    fun `it closes once the page of the host that was chosen is there, there and back`() =
        runTest {
            val app = two()
            val list = list(app)
            val closings = closings(app)
            for (chosen in listOf(studio, mac)) {
                list.open()
                runCurrent()
                list.choose(chosen.id())
                assertEquals(chosen.id(), list.opening.value)
                runCurrent()
                assertNull(list.opening.value)
            }
            assertEquals(listOf(studio.id(), mac.id()), closings)
        }

    @Test
    fun `it does not wait for the link of the host before, which may take its time to close`() =
        runTest {
            val app = two()
            val list = list(app)
            val closes = CompletableDeferred<Unit>()
            app.rust.closes = { closes.await() }
            list.choose(studio.id())
            runCurrent()
            assertFalse(app.pages.ownScreen.isOpen.value)
            assertEquals(studio.id(), app.pages.host)
            closes.complete(Unit)
        }

    @Test
    fun `a host that has revoked the phone meanwhile is not waited for`() =
        runTest {
            val app = two()
            val list = list(app)
            list.choose(studio.id())
            runCurrent()
            app.comes()
            app.says(Standing.Over(ReachFailed.NotPaired))
            list.open()
            list.choose(mac.id())
            runCurrent()
            list.open()
            list.choose(studio.id())
            runCurrent()
            assertNull(list.opening.value)
            assertTrue("the user is still in the list", app.pages.ownScreen.isOpen.value)
            assertEquals(mac.id(), app.pages.host)
        }

    @Test
    fun `a host that may still list the phone is told of after each start, until the OK`() =
        runTest {
            val app = two()
            app.rust.unpairs = { Unpaired.NotConfirmed }
            val list = list(app)
            list.look(list.all.value.single { it.id == studio.id() })
            list.unpair()
            list.unpairNow()
            runCurrent()
            assertNull("back in the list", list.one.value)
            assertEquals(listOf("Mac"), list.all.value.map { it.name })
            assertEquals(listOf("Studio" to false), list.told())

            val next = start(app.phone)
            val again = list(next)
            assertEquals(listOf("Studio" to false), again.told())
            again.knows(studio.id())
            runCurrent()
            assertEquals(emptyList<Any>(), again.told())
            assertEquals(emptyList<Any>(), list(start(next.phone)).told())
        }

    @Test
    fun `a host that is still being paired with is unpaired after that, and room is no matter`() =
        runTest {
            val app = two()
            val list = list(app)
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            list.look(list.all.value.single { it.id == studio.id() })
            val one = checkNotNull(list.one.value)
            list.unpair()
            list.unpairNow()
            advanceTimeBy(1.minutes)
            assertEquals(Unpairing.GoesOn, one.unpairing)
            assertSame(one, list.one.value)

            attempt.failed(PairFailed.Stopped)
            runCurrent()
            assertEquals("it never said more", Unpairing.GoesOn, one.unpairing)
            assertNull("back in the list", list.one.value)
            assertEquals(listOf("Mac"), list.all.value.map { it.name })
        }

    private fun HostList.told() = removed.value.map { it.name to it.isAsked }
}
