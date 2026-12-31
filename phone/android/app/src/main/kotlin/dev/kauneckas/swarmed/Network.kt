package dev.kauneckas.swarmed

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import dev.kauneckas.swarmed.notices.CallsAtRest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.buffer
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/** What Android says of the network that the phone uses. */
sealed interface Network {
    /** Android has said nothing yet. */
    data object Unknown : Network

    /** The phone is offline. */
    data object None : Network

    data class There(
        /** Tells it from every other one, also from the same Wi-Fi at another time. */
        val which: Long,
        /** Whether it leads nowhere before somebody signs in, as in a hotel. */
        val wantsSignIn: Boolean = false,
        /** Whether Android keeps the app off it, as it does with one that is not before the user. */
        val isBlocked: Boolean = false,
    ) : Network
}

/** What Android says of the network from when it is collected on, and never anything after that. */
fun interface Networks {
    fun watch(): Flow<Network>
}

/**
 * By a callback, which Android calls for each change: nothing here asks again and again.
 *
 * As it is registered it is called at once if there is a network, and else not at all. So one that
 * hears nothing [SOON] asks a single time. Not before that: as the user comes to the app, Android may
 * say for a moment that there is none, since it still keeps the app off it.
 */
class AndroidNetworks(
    context: Context,
) : Networks {
    private val android = context.getSystemService(ConnectivityManager::class.java)

    override fun watch(): Flow<Network> =
        callbackFlow {
            val hears = Hears { trySend(it) }
            android.registerDefaultNetworkCallback(hears)
            launch {
                delay(SOON)
                hears.heardNothing(android.activeNetwork)
            }
            awaitClose { android.unregisterNetworkCallback(hears) }
        }.buffer(Channel.CONFLATED).distinctUntilChanged()

    private companion object {
        val SOON = 200.milliseconds
    }
}

/** Android calls it on a thread of its own. */
private class Hears(
    private val says: (Network) -> Unit,
) : ConnectivityManager.NetworkCallback() {
    private var last: Network = Network.Unknown

    /** Goes by [active], what Android says when asked, unless the callback knows better by now. */
    @Synchronized
    fun heardNothing(active: android.net.Network?) {
        if (last != Network.Unknown) return
        say(active?.let { Network.There(it.networkHandle) } ?: Network.None)
    }

    /** It comes right after each new network, and with whatever changes about that. */
    @Synchronized
    override fun onCapabilitiesChanged(
        network: android.net.Network,
        networkCapabilities: NetworkCapabilities,
    ) {
        val portal = NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL
        val now = there(network) ?: Network.There(network.networkHandle)
        say(now.copy(wantsSignIn = networkCapabilities.hasCapability(portal)))
    }

    @Synchronized
    override fun onBlockedStatusChanged(
        network: android.net.Network,
        blocked: Boolean,
    ) {
        there(network)?.let { say(it.copy(isBlocked = blocked)) }
    }

    /** Only of the last network, once there is no other in its place. */
    @Synchronized
    override fun onLost(network: android.net.Network) = say(Network.None)

    private fun there(network: android.net.Network): Network.There? =
        (last as? Network.There)?.takeIf { it.which == network.networkHandle }

    private fun say(now: Network) {
        last = now
        says(now)
    }
}

/**
 * Whether the phone is to be linked to a host now. Whoever keeps a link goes by it: it rests as long
 * as it is not [isUp], and is looked at anew whenever [times] is another.
 */
data class Wanted(
    val isUp: Boolean,
    /** How often there was a reason to try at once, since the app started. */
    val times: Int = 0,
    /** How often the user came to the app. */
    val visits: Int = 0,
    /**
     * Whether the user has the app open, or left it a moment ago, whatever the network. No link goes by
     * it. But the one call that a closed app makes ([CallsAtRest]) is not made then.
     */
    val isOpen: Boolean = isUp,
)

/**
 * When the app looks after its links, and what it knows of the network meanwhile.
 *
 * - **Only while the user has the app before them.** Android takes the network from an app a few
 *   seconds after that. A link that is ended before says goodbye to its host, and one that is not
 *   lies there dead, with the wait for its next try growing. So each rests [SOON] after the user left,
 *   and nothing here runs until they are back: no callback of Android's either.
 * - **Never while the app is locked,** as if they were not back yet.
 * - **Never without a network.** Then there is nothing to try, and Android says when there is one.
 * - **At once when something changed that may help:** the user came, a network came, another took its
 *   place, somebody signed in there, or Android lets the app on it again. What it says first after it
 *   was asked is how things are, and no change.
 */
class Watch(
    /** Whether the user has the app before them, open or locked. No link goes by it. */
    val isInFront: Flow<Boolean>,
    /** Whether the user has the app before them, and it is open. */
    val inUse: Flow<Boolean>,
    private val networks: Networks,
    scope: CoroutineScope,
) {
    private val last = MutableStateFlow<Network>(Network.Unknown)
    private val wants = MutableStateFlow(Wanted(isUp = false))

    /** What Android said last. While the user is not in the app it may be old. */
    val network: StateFlow<Network> = last.asStateFlow()

    val wanted: StateFlow<Wanted> = wants.asStateFlow()

    init {
        scope.launch {
            inUse.distinctUntilChanged().collectLatest { if (it) comes() else leaves() }
        }
    }

    private suspend fun comes() {
        val before = wants.value
        val isUp = last.value != Network.None
        wants.value = Wanted(isUp, before.times + 1, before.visits + 1, isOpen = true)
        var isFirst = true
        networks.watch().collect { now ->
            hears(now, isFirst)
            isFirst = false
        }
    }

    private fun hears(
        now: Network,
        isFirst: Boolean,
    ) {
        val isUp = now != Network.None
        val isBetter = !isFirst && now.mayHelpAfter(last.value)
        val helps = isUp && (isBetter || !wants.value.isUp)
        last.value = now
        wants.value = wants.value.run { copy(isUp = isUp, times = if (helps) times + 1 else times) }
    }

    private suspend fun leaves() {
        delay(SOON)
        wants.value = wants.value.copy(isUp = false, isOpen = false)
    }

    private fun Network.mayHelpAfter(before: Network): Boolean {
        if (this !is Network.There || before !is Network.There) return false
        val isAnother = which != before.which
        val isFree = before.isBlocked && !isBlocked
        val isSignedIn = before.wantsSignIn && !wantsSignIn
        return isAnother || isFree || isSignedIn
    }

    companion object {
        /** Android cuts an app off about 5 s after the user left it. */
        val SOON = 3.seconds
    }
}
