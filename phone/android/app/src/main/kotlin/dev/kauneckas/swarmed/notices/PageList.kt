package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.StillWaits
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

/**
 * What the page of the host that is shown says of the sessions that wait, for as long as that counts.
 *
 * It does while the user has the app before them, and the link is up over which the page heard it. A page
 * may be there for hours after that and know nothing of what came meanwhile. The notices are for that
 * very time, and so no such list may take one away.
 */
internal class PageList(
    shown: Flow<Shown>,
    private val waits: StateFlow<StillWaits?>,
    /** Whether the user has the app before them, and it is open. */
    inUse: Flow<Boolean>,
    scope: CoroutineScope,
) {
    @OptIn(ExperimentalCoroutinesApi::class)
    private val overThisLink: Flow<StillWaits?> =
        shown.whileUp().flatMapLatest { up ->
            up?.let { saidFromNowOn(it.host.id) } ?: flowOf(null)
        }

    /** Null while nothing counts. The same said again is another value. */
    val now: StateFlow<StillWaits?> =
        combine(overThisLink, inUse) { said, isInUse -> said.takeIf { isInUse } }
            .stateIn(scope, SharingStarted.Eagerly, null)

    fun of(host: HostId): Set<Long>? = now.value?.takeIf { it.host == host }?.sessions

    private fun saidFromNowOn(host: HostId): Flow<StillWaits?> {
        val before = waits.value
        return waits.map { said -> said.takeIf { it !== before && it?.host == host } }
    }
}
