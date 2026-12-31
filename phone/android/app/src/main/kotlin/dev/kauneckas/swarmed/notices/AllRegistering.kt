package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Pushes
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The [Registering] of each host, which hears here of what it goes by: the host's link, what Android lets
 * the app show, and that the host is forgotten.
 */
internal class AllRegistering(
    private val kept: NoticesOfHosts,
    private val lets: StateFlow<AndroidLets>,
    /** Beside the main thread, for as long as the app runs. */
    private val scope: CoroutineScope,
    private val steps: (NoticesDisk) -> DoesSteps,
) {
    private val all = MutableStateFlow(emptyMap<HostId, Registering>())
    private val jobs = mutableMapOf<HostId, Job>()

    val now: StateFlow<Map<HostId, Registering>> = all.asStateFlow()

    /** Goes on until it is cancelled. */
    suspend fun follows(shown: Flow<Shown>) =
        coroutineScope {
            launch { kept.hosts.collect(::are) }
            launch { lets.collect { now -> all.value.values.forEach { it.lets(now) } } }
            shown.whileUp().collectLatest { up ->
                up?.pushes?.let { linked(up.host.id, it) }
            }
        }

    private fun are(disks: Map<HostId, NoticesDisk>) {
        val before = all.value
        (before.keys - disks.keys).forEach { jobs.remove(it)?.cancel() }
        all.value =
            disks.mapValues { (id, disk) -> before[id] ?: begins(id, disk) }
    }

    private fun begins(
        id: HostId,
        disk: NoticesDisk,
    ): Registering {
        val registering = Registering(steps(disk), disk, scope, lets.value)
        jobs[id] =
            scope.launch {
                // As the app starts, and once the host is forgotten. Else a run is under way already.
                disk.now.map { it.isGone }.distinctUntilChanged().collect {
                    val left = disk.now.value.left
                    if (left.isNotEmpty()) registering.tidies()
                }
            }
        return registering
    }

    /** For as long as the link to the [host] is up. */
    private suspend fun linked(
        host: HostId,
        over: Pushes,
    ) {
        val registering = all.mapNotNull { it[host] }.firstOrNull() ?: return
        try {
            registering.linked(over)
            awaitCancellation()
        } finally {
            withContext(NonCancellable) { registering.linked(null) }
        }
    }
}
