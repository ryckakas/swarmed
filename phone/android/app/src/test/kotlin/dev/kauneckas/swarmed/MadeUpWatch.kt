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

/** What Android gives an app on a phone with much memory, in bytes. */
const val LARGE_HEAP = 512L * 1024 * 1024

/** The bridge of an app with this [heap], on a phone whose [network] is this one. */
fun madeUpBridge(
    beside: CoroutineDispatcher,
    network: StateFlow<Network> = MutableStateFlow(Network.There(1)),
    heap: Long = LARGE_HEAP,
    copies: CoroutineDispatcher = beside,
    isIn24Hours: () -> Boolean = { true },
) = Bridge("0.1.0", network, isIn24Hours, beside, heap, copies)
