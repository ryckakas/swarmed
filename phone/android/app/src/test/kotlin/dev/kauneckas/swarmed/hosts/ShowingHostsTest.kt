package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.minutes

/** That the user goes from one host to another, and only the one that is shown is ever called. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ShowingHostsTest : StartsHosts() {
    private val Started.name get() = onHost.host.name

    /** The app with two hosts, the Mac shown, and with what was asked until now left out. */
    private suspend fun TestScope.two(app: Started) {
        app.pairs(studio)
        app.pairs(mac, "Mac")
        runCurrent()
        app.rust.calls.clear()
    }

    @Test
    fun `another host is shown, with the one link there is`() =
        started { app ->
            two(app)
            app.hosts.show(studio.id())
            assertEquals("Studio", app.name)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            assertArrayEquals(
                studio.host.id,
                app.rust.links
                    .single()
                    .host.id,
            )
            assertEquals(listOf("0 keeps", "1 closes", "1 is closed"), app.rust.calls)
        }

    /** As on a dead network, where a phone waits for its host to hear that it goes. */
    @Test
    fun `there and back while the first link still closes has each open after the last one`() =
        started { app ->
            two(app)
            val gone = CompletableDeferred<Unit>()
            app.rust.closes = { gone.await() }
            backgroundScope.launch { app.hosts.show(studio.id()) }
            assertEquals("it is shown before that", "Studio", app.name)
            backgroundScope.launch { app.hosts.show(mac.id()) }
            assertEquals("it waits for its phone", "Studio", app.name)
            assertEquals(listOf("0 keeps", "1 closes"), app.rust.calls)
            gone.complete(Unit)
            assertEquals("Mac", app.name)
            val calls =
                listOf("0 keeps", "1 closes", "1 is closed", "1 keeps", "0 closes", "0 is closed")
            assertEquals(calls, app.rust.calls)
            assertEquals(1, app.rust.links.size)
        }

    @Test
    fun `a host that is not shown is never called, however often another is`() =
        started { app ->
            val codes = (1..4).map(::MadeUpCode)
            codes.forEach { app.pairs(it, "Host") }
            runCurrent()
            app.rust.calls.clear()
            val order = listOf(0, 1, 0, 2, 3, 0, 3, 1, 1, 2)
            var before = 3
            for (next in order) {
                app.hosts.show(codes[next].id())
                app.rust.links
                    .single()
                    .says(up)
                runCurrent()
                advanceTimeBy(10.minutes)
                val calls = listOf("$next keeps", "$before closes", "$before is closed")
                assertEquals(if (next == before) emptyList() else calls, app.rust.calls)
                app.rust.calls.clear()
                before = next
            }
        }

    @Test
    fun `the one that is shown, an unknown one and one that is not paired change nothing`() =
        started { app ->
            app.pairs(studio)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            app.pairs(mac, "Mac")
            app.tries(MadeUpCode(3))
            runCurrent()
            app.rust.calls.clear()
            val before = entries().map { it.written() }
            val shown = app.onHost
            for (code in listOf(mac, studio, MadeUpCode(3), MadeUpCode(4))) {
                app.hosts.show(code.id())
                assertSame(shown, app.onHost)
            }
            assertEquals(before, entries().map { it.written() })
            assertEquals(emptyList<String>(), app.rust.calls)
        }

    @Test
    fun `the one that was shown last is shown at the next start`() =
        started { app ->
            two(app)
            app.hosts.show(studio.id())
            assertEquals("Studio", Started(this).name)
            app.hosts.show(mac.id())
            assertEquals("Mac", Started(this).name)
        }

    /** What a write meets is the same as with a full disk. */
    @Test
    fun `a full disk stops nobody, and is told once it has room again`() =
        started { app ->
            two(app)
            val inTheWay = studio.blocked()
            app.hosts.show(studio.id())
            assertEquals("Studio", app.name)
            assertEquals("the next start knows no better", "Mac", Started(this).name)
            app.hosts.show(mac.id())
            app.hosts.show(studio.id())
            assertEquals("Studio", app.name)
            inTheWay.freed()
            advanceTimeBy(2.minutes)
            assertEquals("Studio", Started(this).name)
        }

    @Test
    fun `a host whose key cannot be read is shown as such, and the way back is free`() =
        started { first ->
            two(first)
            val app = Started(this)
            safe.opens = false
            app.hosts.show(studio.id())
            assertEquals("Studio", (app.shown as Shown.KeyUnreadable).host.name)
            assertEquals(emptyList<MadeUpLink>(), app.rust.links)
            app.hosts.show(mac.id())
            assertEquals("Mac", app.name)
            assertEquals(1, app.rust.links.size)
        }

    @Test
    fun `a pairing with a third host goes on as another is shown`() =
        started { app ->
            two(app)
            val rack = MadeUpCode(3)
            val attempt = app.tries(rack)
            attempt.phone.pair(rack, "a phone")
            app.hosts.show(studio.id())
            assertEquals("Studio", app.name)
            assertEquals(0, (attempt.phone as MadeUpPhone).closed)
            attempt.failed(PairFailed.Refused)
            assertEquals("Studio", app.name)
            assertEquals(1, app.rust.links.size)
        }

    /** A phone does one thing at a time, so that a link would end the pairing. */
    @Test
    fun `a host that is being paired with is shown without a link until that is over`() {
        for (yes in listOf(false, true)) {
            started { app ->
                two(app)
                val attempt = app.tries(studio)
                attempt.phone.pair(studio, "a phone")
                app.hosts.show(studio.id())
                assertEquals("Studio", app.name)
                assertNull("nobody knows yet", app.onHost.link.value)
                app.hosts.tryAgain()
                assertEquals(emptyList<MadeUpLink>(), app.rust.links)
                val calls = listOf("0 pairs", "1 closes", "1 is closed")
                assertEquals(calls, app.rust.calls)
                if (yes) attempt.paired() else attempt.failed(PairFailed.Stopped)
                assertEquals(Standing.Reaching(null), app.onHost.link.value)
                assertEquals(1, app.rust.links.size)
                folder.deleteRecursively()
            }
        }
    }

    @Test
    fun `the phone of the host before is left to a pairing with it`() =
        started { app ->
            two(app)
            val attempt = app.tries(mac)
            val phone = attempt.phone as MadeUpPhone
            phone.pair(mac, "a phone")
            app.hosts.show(studio.id())
            assertEquals(0, phone.closed)
            attempt.failed(PairFailed.Stopped)
            runCurrent()
            assertEquals("it rests after that", 1, phone.closed)
            assertEquals("Studio", app.name)
        }

    @Test
    fun `only a pairing changes the number of a host's pairing`() =
        started { app ->
            val first = app.pairs(studio)
            app.pairs(mac, "Mac")
            val number = { of: MadeUpCode ->
                app.hosts.all.value
                    .first { it.id == of.id() }
                    .pairing
            }
            val before = number(studio) to number(mac)
            assertEquals(first.pairing, before.first)
            app.hosts.show(studio.id())
            app.hosts.describe(studio.id(), "Attic", HostColour.Berry)
            app.tries(studio).failed(PairFailed.NotKnown)
            app.hosts.show(mac.id())
            app.hosts.show(studio.id())
            app.rust.links
                .single()
                .says(up)
            runCurrent()
            assertEquals(before, number(studio) to number(mac))
            assertEquals(before.first, app.onHost.host.pairing)
            app.pairs(studio)
            assertTrue(number(studio) != before.first)
            assertEquals("as the screens hear it", number(studio), app.onHost.host.pairing)
            assertEquals(before.second, number(mac))
        }

    @Test
    fun `whichever host it is can be named and coloured`() =
        started { app ->
            app.pairs(studio)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            app.pairs(MadeUpCode(3), "Rack")
            app.pairs(mac, "Mac")
            val shown = app.onHost
            for ((code, name) in listOf(MadeUpCode(3) to "Cellar", studio to "Attic")) {
                val saved = app.hosts.describe(code.id(), name, HostColour.Berry)
                assertEquals(name, (saved as Saved.Yes).host.name)
                assertSame("the one that is shown is as it was", shown, app.onHost)
            }
            assertEquals(listOf("Attic", "Cellar", "Mac"), app.names())
            assertEquals(listOf("Attic", "Cellar", "Mac"), Started(this).names())
            app.hosts.show(MadeUpCode(3).id())
            assertEquals("Cellar", app.name)
            assertEquals(HostColour.Berry, app.onHost.host.colour)
        }

    private fun Started.names() = hosts.all.value.map { it.name }
}
