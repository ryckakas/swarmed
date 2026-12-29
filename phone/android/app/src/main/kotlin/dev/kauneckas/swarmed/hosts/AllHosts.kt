package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Every host that the phone knows, for the screens, in an order that only another name changes. */
internal class AllHosts {
    private val all = MutableStateFlow(emptyList<KnownHost>())

    val now: StateFlow<List<KnownHost>> = all.asStateFlow()

    /** These are all of them now, as their files have them. */
    fun are(entries: List<Entry>) {
        all.value = entries.map(Entry::known).sortedWith(BY_NAME)
    }

    private companion object {
        /** Two may have the same name. What tells them apart then is nothing that a user sees. */
        val BY_NAME: Comparator<KnownHost> =
            compareBy<KnownHost, String>(String.CASE_INSENSITIVE_ORDER) { it.name }
                .thenBy { it.id.hashed() }
    }
}
