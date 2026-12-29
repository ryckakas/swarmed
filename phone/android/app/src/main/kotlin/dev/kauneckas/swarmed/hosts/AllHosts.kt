package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The hosts for the screens: those that the phone knows, and those that the user removed and that may
 * still list the phone. Only another name changes their order.
 */
internal class AllHosts {
    private val there = MutableStateFlow(emptyList<KnownHost>())
    private val gone = MutableStateFlow(emptyList<RemovedHost>())

    val known: StateFlow<List<KnownHost>> = there.asStateFlow()
    val removed: StateFlow<List<RemovedHost>> = gone.asStateFlow()

    /** These are all that have a file now. */
    fun are(entries: Collection<Entry>) {
        val all = entries.sortedWith(BY_NAME)
        gone.value = all.filter { it.removed == Removed.MayBeListed }.map(Entry::removedHost)
        there.value = all.filter(Entry::isKnown).map(Entry::known)
    }

    private companion object {
        /** Two may have the same name. What tells them apart then is nothing that a user sees. */
        val BY_NAME: Comparator<Entry> =
            compareBy<Entry, String>(String.CASE_INSENSITIVE_ORDER) { it.name }
                .thenBy { it.id.hashed() }
    }
}
