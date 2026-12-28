package dev.kauneckas.swarmed

import android.app.Application
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowNetwork
import org.robolectric.shadows.ShadowNetworkCapabilities
import kotlin.time.Duration.Companion.seconds

/** What the app makes of the calls that Android makes as the phone's network changes. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which watches the network too.
@Config(application = Application::class)
class AndroidNetworksTest {
    private val app = RuntimeEnvironment.getApplication()
    private val android = shadowOf(app.getSystemService(ConnectivityManager::class.java))
    private val said = mutableListOf<Network>()
    private val wifi = ShadowNetwork.newInstance(1)
    private val mobile = ShadowNetwork.newInstance(2)
    private val plain = ShadowNetworkCapabilities.newInstance()
    private val portal =
        ShadowNetworkCapabilities.newInstance().also {
            shadowOf(it).addCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL)
        }
    private val callback get() = android.networkCallbacks.single()

    private fun TestScope.watch(): Job {
        val job = backgroundScope.launch { AndroidNetworks(app).watch().collect { said += it } }
        runCurrent()
        return job
    }

    private fun TestScope.says(does: ConnectivityManager.NetworkCallback.() -> Unit): Network {
        callback.does()
        runCurrent()
        return said.last()
    }

    private fun there(network: android.net.Network) = Network.There(network.networkHandle)

    @Test
    fun `each network counts with what Android says of it`() =
        runTest {
            watch()
            assertEquals(there(wifi), says { onCapabilitiesChanged(wifi, plain) })
            says { onBlockedStatusChanged(wifi, false) }
            assertEquals("that is nothing new", 1, said.size)
            val wants = there(wifi).copy(wantsSignIn = true)
            assertEquals(wants, says { onCapabilitiesChanged(wifi, portal) })
            val blocked = wants.copy(isBlocked = true)
            assertEquals(blocked, says { onBlockedStatusChanged(wifi, true) })
            val signedIn = blocked.copy(wantsSignIn = false)
            assertEquals(signedIn, says { onCapabilitiesChanged(wifi, plain) })
            assertEquals(there(wifi), says { onBlockedStatusChanged(wifi, false) })
            assertEquals(there(mobile), says { onCapabilitiesChanged(mobile, plain) })
            assertEquals(Network.None, says { onLost(mobile) })
        }

    @Test
    fun `a phone is offline if Android says nothing for a moment and knows of no network`() =
        runTest {
            android.setActiveNetworkInfo(null)
            watch()
            assertEquals("it may still say one", emptyList<Network>(), said)
            advanceTimeBy(1.seconds)
            assertEquals(listOf(Network.None), said)
            assertEquals(there(wifi), says { onCapabilitiesChanged(wifi, plain) })
        }

    @Test
    fun `what Android said by itself counts more than what it says when asked`() =
        runTest {
            android.setActiveNetworkInfo(null)
            watch()
            says { onCapabilitiesChanged(wifi, plain) }
            advanceTimeBy(1.seconds)
            assertEquals(listOf<Network>(there(wifi)), said)
        }

    @Test
    fun `Android calls nobody any more once nobody watches`() =
        runTest {
            val job = watch()
            assertEquals(1, android.networkCallbacks.size)
            job.cancel()
            runCurrent()
            assertEquals(0, android.networkCallbacks.size)
        }
}
