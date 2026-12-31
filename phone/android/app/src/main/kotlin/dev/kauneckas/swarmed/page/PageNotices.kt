package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull

/**
 * What the page of the host that is shown said last of the sessions that wait for the user: a notice of
 * any other session of this [host] is of no use any more.
 *
 * It is no data class, so that a list which the page says again is another one: it says so after each
 * new link, and there may be a notice by then that was not there before.
 */
class StillWaits(
    val host: HostId,
    /** By their numbers on the host. */
    val sessions: Set<Long>,
)

/**
 * What the page of one host and the app have to say to each other about notices. Names and texts are
 * not among it: those are the host's to send.
 */
internal class PageNotices(
    /** The page says that these sessions wait and no other. It is called on a thread of the app's. */
    val waits: (Set<Long>) -> Unit = {},
) {
    /** No data class: the same session once more is another wish, however soon it comes. */
    private class Wish(
        val session: Long,
    )

    private val next = MutableStateFlow<Wish?>(null)

    /** The user wants to see this [session]. What they wanted before counts no more. */
    fun opens(session: Long) {
        next.value = Wish(session)
    }

    /** Whatever they wanted to see and the page has not heard of is nothing to it any more. */
    fun forgets() {
        next.value = null
    }

    /**
     * Has [says] tell the page each session that the user wants to see, until this is cancelled. Each is
     * told once, to the first page that there is for it: one that the user loads anew does not go back
     * to where a notice led long ago.
     */
    suspend fun tells(says: (Long) -> Unit) =
        next.filterNotNull().collect { if (next.compareAndSet(it, null)) says(it.session) }
}
