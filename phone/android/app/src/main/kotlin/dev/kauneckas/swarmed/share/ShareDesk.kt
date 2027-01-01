package dev.kauneckas.swarmed.share

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What the app's own screen says of shares now. */
internal sealed interface ShareShows {
    /** One of before cannot be read any more. */
    data object Lost : ShareShows

    /** What became of the one that came last. */
    class Over(
        val said: Said,
    ) : ShareShows

    /** Whether [next] is to take the place of [first]. */
    class Asks(
        val first: Share,
        val next: Share,
    ) : ShareShows

    /** The user wanted to see what waits. */
    class Waits(
        val share: Share,
    ) : ShareShows
}

/** Which screen about a share the user has opened, and which question they have turned away from. */
internal class ShareDesk {
    private val open = MutableStateFlow(false)
    private val turnedFrom = MutableStateFlow(0L)

    val isOpen: StateFlow<Boolean> = open.asStateFlow()

    /** The number of the newcomer that the user did not want to be asked about for now. */
    val later: StateFlow<Long> = turnedFrom.asStateFlow()

    /** The user wants to see what waits, and to be asked again. */
    fun opens() {
        turnedFrom.value = 0
        open.value = true
    }

    /** The user is done, or goes back while this [next] one is asked about. */
    fun closes(next: Share? = null) {
        next?.let { turnedFrom.value = it.number }
        open.value = false
    }
}

/** What there is to show of it, or null: then whatever else the app has is on the screen. */
@Composable
internal fun Shares.shows(): ShareShows? {
    val lost by isLost.collectAsState()
    val said by said.collectAsState()
    val now by waiting.collectAsState()
    val isOpen by desk.isOpen.collectAsState()
    val later by desk.later.collectAsState()
    val placing by placing.now.collectAsState()
    val over = said
    val (first, next) = now.first to now.next
    return when {
        lost -> ShareShows.Lost

        over != null -> ShareShows.Over(over)

        first == null -> null

        // Not about one that is just being put somewhere: that one goes by itself.
        next != null && next.number != later && placing == null -> ShareShows.Asks(first, next)

        isOpen -> ShareShows.Waits(first)

        else -> null
    }
}
