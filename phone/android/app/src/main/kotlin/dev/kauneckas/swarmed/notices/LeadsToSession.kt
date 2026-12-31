package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.page.HostPages
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/**
 * Leads the user to what they pressed: the host is shown, and its page opens the session.
 *
 * - **Nothing of it happens before the app is open.** Until then it is in memory alone, and a newer press
 *   takes its place.
 * - **A pairing that goes on stays where it is,** above whatever is shown.
 * - A host that is gone by then opens nothing but the app.
 *
 * It is for Android's main thread.
 */
internal class LeadsToSession(
    private val hosts: Hosts,
    private val pages: HostPages,
    /** Whether the user has the app before them, and it is open. */
    private val inUse: StateFlow<Boolean>,
) {
    suspend fun follows(tapped: Flow<Tapped?>) =
        tapped.collectLatest { now ->
            inUse.first { it }
            val host = now?.let { hostOf(it) }
            if (host != null) {
                hosts.show(host)
                if (now.session != null) pages.opens(host, now.session) else comesUp(host)
            }
        }

    private suspend fun hostOf(tapped: Tapped): HostId? =
        // Only one that is paired has notices, and only once the files were read.
        hosts.notices
            .all()
            .filterValues { !it.now.value.isGone }
            .keys
            .find { it.hashed() == tapped.host }

    /** The page as the user left it, in place of the app's own screen. */
    private suspend fun comesUp(host: HostId) {
        // The pages follow a moment after the hosts. One whose key cannot be read has none.
        val page = withTimeoutOrNull(SOON) { pages.alive.first { it.shown?.id == host } }
        if (page != null) pages.ownScreen.closes()
    }

    private companion object {
        val SOON = 2.seconds
    }
}
