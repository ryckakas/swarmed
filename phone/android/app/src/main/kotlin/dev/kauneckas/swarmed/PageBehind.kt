package dev.kauneckas.swarmed

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Sight

/** What the app's own screen goes by of the page of the host that it is about. */
internal class PageBehind(
    val sight: Sight = Sight(),
    /** Null while there is no page that could be seen. */
    val stands: PageStands? = null,
    /** Whose page it is, or null without one. */
    private val host: HostId? = null,
    private val newer: List<String> = emptyList(),
    /** Whether the page knows what other apps shared, or null as long as it has not said. */
    val knowsShares: Boolean? = null,
    /** Has the page tried once more, where [stands] says that it cannot be seen. */
    val onTry: () -> Unit = {},
) {
    /**
     * What the page says that a newer app would add, if it is the page of this host. As another host is
     * shown its page follows a moment later, and the words of one are not to stand under the other's name.
     */
    fun newerOf(host: KnownHost?): List<String> = if (host?.id == this.host) newer else emptyList()
}
