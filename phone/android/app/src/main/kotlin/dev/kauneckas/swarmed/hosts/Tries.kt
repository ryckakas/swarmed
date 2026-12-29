package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first

/**
 * The last try with each host, until it has ended. Whoever changes it sees to it that they are alone.
 * Anybody may wait for an end meanwhile, which could not come if they kept the others out.
 */
internal class Tries<T : Any> {
    private val each = MutableStateFlow(emptyMap<HostId, T>())

    operator fun get(host: HostId): T? = each.value[host]

    operator fun contains(host: HostId?): Boolean = host in each.value

    operator fun set(
        host: HostId,
        next: T,
    ) {
        each.value += host to next
    }

    /** Whether it was this one. If a later one has its place, that goes on. */
    fun ends(
        host: HostId,
        last: T,
    ): Boolean {
        val isLast = each.value[host] === last
        if (isLast) each.value -= host
        return isLast
    }

    /** Waits until there is none with this [host]. By then another may have begun. */
    suspend fun haveEnded(host: HostId) {
        each.first { host !in it }
    }
}
