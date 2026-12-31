package dev.kauneckas.swarmed

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** When the phone is to be linked, over a network and a user that do what a test says. */
@OptIn(ExperimentalCoroutinesApi::class)
class WatchTest {
    private val inUse = MutableStateFlow(false)
    private val android = MutableSharedFlow<Network>(extraBufferCapacity = 8)
    private var watched = 0
    private val networks = Networks { android.also { watched++ } }

    /** A screen of the app is there all the time, maybe a locked one, which is no reason for a link. */
    private fun TestScope.watch() =
        Watch(MutableStateFlow(true), inUse, networks, backgroundScope).also { runCurrent() }

    /** Whether there are links now, and how often each was to be tried. */
    private val Watch.now get() = wanted.value.isUp to wanted.value.times

    private fun TestScope.says(vararg now: Network) {
        now.forEach { assertTrue(android.tryEmit(it)) }
        runCurrent()
    }

    private fun TestScope.user(isThere: Boolean) {
        inUse.value = isThere
        runCurrent()
    }

    @Test
    fun `nothing is linked or asked before the user comes`() =
        runTest {
            val watch = watch()
            advanceTimeBy(5.minutes)
            assertEquals(Wanted(isUp = false), watch.wanted.value)
            assertEquals(0, watched)
        }

    @Test
    fun `it rests 3 s after the user left, and tries at once when they are back`() =
        runTest {
            val watch = watch()
            user(isThere = true)
            assertEquals(true to 1, watch.now)
            says(Network.There(1))
            assertEquals("what Android says first is no change", true to 1, watch.now)

            user(isThere = false)
            assertEquals(0, android.subscriptionCount.value)
            advanceTimeBy(3.seconds)
            assertEquals(true to 1, watch.now)
            advanceTimeBy(1.milliseconds)
            assertEquals(false to 1, watch.now)
            advanceTimeBy(5.minutes)
            assertEquals(false to 1, watch.now)

            user(isThere = true)
            assertEquals(true to 2, watch.now)
            // The network may be another by now, and the try goes over that already.
            says(Network.There(2))
            assertEquals(true to 2, watch.now)
            assertEquals(2, watch.wanted.value.visits)
        }

    @Test
    fun `a user who is back within 3 s finds the link, which is looked at`() =
        runTest {
            val watch = watch()
            user(isThere = true)
            user(isThere = false)
            advanceTimeBy(2.seconds)
            user(isThere = true)
            advanceTimeBy(1.minutes)
            assertEquals(true to 2, watch.now)
        }

    @Test
    fun `without a network it rests at once, and tries as soon as there is one`() =
        runTest {
            val watch = watch()
            user(isThere = true)
            says(Network.There(1), Network.None)
            assertEquals(false to 1, watch.now)
            assertEquals(Network.None, watch.network.value)
            says(Network.There(2))
            assertEquals(true to 2, watch.now)
        }

    @Test
    fun `a phone that was offline when the user left tries once Android says that it is not`() =
        runTest {
            val watch = watch()
            user(isThere = true)
            says(Network.None)
            assertEquals(false to 1, watch.now)
            user(isThere = false)
            advanceTimeBy(1.minutes)
            user(isThere = true)
            assertFalse(watch.wanted.value.isUp)
            val before = watch.wanted.value.times
            says(Network.There(2))
            assertEquals(true to before + 1, watch.now)
        }

    @Test
    fun `the app counts as open until 3 s after the user left, whatever the network`() =
        runTest {
            val watch = watch()
            val isOpen = { watch.wanted.value.isOpen }
            assertFalse(isOpen())
            user(isThere = true)
            for (now in listOf(Network.There(1), Network.None, Network.There(2), Network.None)) {
                says(now)
                assertTrue("$now", isOpen())
            }
            repeat(2) {
                user(isThere = false)
                advanceTimeBy(3.seconds)
                assertTrue(isOpen())
                advanceTimeBy(1.milliseconds)
                assertFalse(isOpen())
                user(isThere = true)
                assertFalse("offline still", watch.wanted.value.isUp)
                assertTrue(isOpen())
            }
        }

    @Test
    fun `it tries for each change that may help, and for no other`() =
        runTest {
            val watch = watch()
            user(isThere = true)
            val helps =
                listOf(
                    Network.There(1, wantsSignIn = true) to false,
                    Network.There(1, wantsSignIn = false) to true,
                    Network.There(1, isBlocked = true) to false,
                    Network.There(1, isBlocked = false) to true,
                    Network.There(2) to true,
                    Network.There(2, wantsSignIn = true) to false,
                    Network.There(3, wantsSignIn = true) to true,
                )
            says(Network.There(1))
            for ((now, mayHelp) in helps) {
                val before = watch.wanted.value.times
                says(now)
                assertEquals("$now", if (mayHelp) before + 1 else before, watch.wanted.value.times)
                assertTrue("$now", watch.wanted.value.isUp)
            }
        }
}
