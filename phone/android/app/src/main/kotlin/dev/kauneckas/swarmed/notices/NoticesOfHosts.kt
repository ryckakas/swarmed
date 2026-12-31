package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.flow.StateFlow

/** What is kept of each host for its notices. */
interface NoticesOfHosts {
    /**
     * Every host that the phone is paired with, and each that it has forgotten and of which the push
     * service has still to hear. Empty as long as the files are being read.
     */
    val hosts: StateFlow<Map<HostId, NoticesDisk>>

    /** The same once the files were read. */
    suspend fun all(): Map<HostId, NoticesDisk>
}
