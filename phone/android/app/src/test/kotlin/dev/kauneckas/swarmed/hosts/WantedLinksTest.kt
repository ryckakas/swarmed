package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** When the link to a host rests, is tried at once, and is kept anew after it has ended. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class WantedLinksTest : StartsHosts() {
    private val Started.link get() = rust.links.single()
    private val Started.isAnyOpen get() = rust.phones.any { it.isOpen }
    private val broke = Broke("kept.rs:1")
    private val unfit = Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.1.0", listOf(0u)))

    private fun TestScope.wants(
        isUp: Boolean = true,
        tries: Int = 0,
        visits: Int = 0,
    ) {
        val before = wanted.value
        wanted.value = Wanted(isUp, before.times + tries, before.visits + visits)
        runCurrent()
    }

    @Test
    fun `it rests when it is not wanted, and is tried once for each reason`() =
        started { app ->
            app.pairs(studio)
            runCurrent()
            assertFalse("it tries by itself", app.link.beganAtRest)
            assertEquals(emptyList<String>(), app.link.looks)
            app.link.says(up)
            wants(isUp = false)
            assertEquals(listOf("rest"), app.link.looks)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            wants(isUp = true, tries = 1, visits = 1)
            assertEquals(listOf("rest", "try"), app.link.looks)
            wants(tries = 1)
            assertEquals(listOf("rest", "try", "try"), app.link.looks)
            wants(visits = 1)
            assertEquals(3, app.link.looks.size)
        }

    @Test
    fun `one that is kept anew while the user is away begins at rest, and opens nothing`() =
        started { app ->
            wants(isUp = false)
            app.pairs(studio)
            assertTrue(app.link.beganAtRest)
            val next = Started(this)
            assertTrue(next.link.beganAtRest)
            advanceTimeBy(10.minutes)
            assertEquals(emptyList<String>(), next.link.looks)
            assertFalse(next.isAnyOpen)
            wants(isUp = true, tries = 1, visits = 1)
            assertEquals(listOf("try"), next.link.looks)
            assertTrue(next.isAnyOpen)
        }

    /** The link has looked whether it is wanted, and does not listen yet to whether it still is. */
    @Test
    fun `the user who comes or leaves in the moment in which it begins is not missed`() =
        started { app ->
            wants(isUp = false)
            app.rust.keeping = { wanted.value = Wanted(isUp = true, times = 2, visits = 2) }
            app.pairs(studio)
            runCurrent()
            assertTrue(app.link.beganAtRest)
            assertEquals(listOf("try"), app.link.looks)

            app.rust.keeping = { wanted.value = wanted.value.copy(isUp = false) }
            app.pairs(mac)
            runCurrent()
            assertFalse(app.link.beganAtRest)
            assertEquals(listOf("rest"), app.link.looks)
        }

    @Test
    fun `the user's own try is one of the link there is, but not without a network`() =
        started { app ->
            app.pairs(studio)
            val link = app.link
            app.hosts.tryAgain()
            assertSame(link, app.link)
            assertEquals(listOf("try"), link.looks)
            wants(isUp = false)
            app.hosts.tryAgain()
            assertSame(link, app.link)
            assertEquals(listOf("try", "rest"), link.looks)
        }

    @Test
    fun `after versions that did not fit the user's own try makes another link`() =
        started { app ->
            app.pairs(studio)
            val link = app.link
            link.says(unfit)
            runCurrent()
            app.hosts.tryAgain()
            assertNotSame(link, app.link)
        }

    @Test
    fun `versions that did not fit are tried once more each time the user is back`() =
        started { app ->
            app.pairs(studio)
            app.link.says(unfit)
            advanceTimeBy(10.minutes)
            wants(tries = 1)
            assertEquals("another network does not help", unfit, app.onHost.link.value)
            wants(isUp = false)
            wants(isUp = true, tries = 1, visits = 1)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            app.link.says(unfit)
            assertEquals(unfit, app.onHost.link.value)
            wants(isUp = true, tries = 1, visits = 1)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
        }

    /** Holds that the link that just broke is kept anew after exactly [pause]. */
    private fun TestScope.assertAnewAfter(
        pause: Duration,
        app: Started,
    ) {
        app.link.says(broke)
        runCurrent()
        advanceTimeBy(pause)
        assertEquals(
            "$pause",
            broke,
            app.hosts.shown.value
                .let { (it as Shown.OnHost).link.value },
        )
        advanceTimeBy(1.seconds)
        assertEquals("$pause", Standing.Reaching(null), app.onHost.link.value)
    }

    @Test
    fun `after a mistake in the app it is kept anew, each time after a longer pause`() =
        started { app ->
            app.pairs(studio)
            for (pause in listOf(5, 10, 20, 40, 80, 160, 300, 300)) {
                assertAnewAfter(pause.seconds, app)
            }
            // Up for a moment is no sign that the mistake is gone.
            app.link.says(up)
            advanceTimeBy(1.minutes)
            assertAnewAfter(300.seconds, app)
            app.link.says(up)
            advanceTimeBy(6.minutes)
            assertAnewAfter(5.seconds, app)
        }

    @Test
    fun `after a mistake in the app nothing goes on while the user is away`() =
        started { app ->
            app.pairs(studio)
            app.link.says(broke)
            wants(isUp = false)
            advanceTimeBy(10.minutes)
            assertEquals(broke, app.onHost.link.value)
            wants(isUp = true, tries = 1, visits = 1)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            assertEquals(emptyList<String>(), app.link.looks)
        }

    @Test
    fun `a link that broke is not kept anew while the phone pairs with that host`() =
        started { app ->
            app.pairs(studio)
            app.link.says(broke)
            runCurrent()
            val attempt = app.tries(studio)
            attempt.phone.pair(studio, "a phone")
            advanceTimeBy(1.minutes)
            assertNull((attempt.phone as MadeUpPhone).link)
            attempt.failed(PairFailed.TryAgain)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
        }
}
