package dev.kauneckas.swarmed

import dev.kauneckas.swarmed.page.Bridge
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** The user has the app before them, on a phone that is online, until a test says otherwise. */
class MadeUpWatch(
    scope: CoroutineScope,
) {
    val inFront = MutableStateFlow(true)
    val network = MutableStateFlow<Network>(Network.There(1))
    val watch = Watch(inFront, { network }, scope)
}

/** The bridge of an app on a phone whose [network] is this one. */
fun madeUpBridge(
    beside: CoroutineDispatcher,
    network: StateFlow<Network> = MutableStateFlow(Network.There(1)),
) = Bridge("0.1.0", network, beside)
