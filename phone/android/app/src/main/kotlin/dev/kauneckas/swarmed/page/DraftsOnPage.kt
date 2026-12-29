package dev.kauneckas.swarmed.page

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Whether the page that is there has the [Draft]s of its host, and hands over its own: what the user has
 * to know of that, beside what [DraftsDisk] says of the disk. It is for any thread.
 */
internal class DraftsOnPage {
    private val changing = Any()

    /** Where there is something that the page was not given, and has said nothing of since. */
    private var notGiven = emptySet<String>()
    private val held = MutableStateFlow(false)
    private val unheard = MutableStateFlow(false)

    /**
     * Whether the page takes care of what is typed in it: it has said that it hands over each change. So
     * nothing is lost with it.
     */
    @Volatile
    var isInHand = false
        private set

    /**
     * Whether something is kept that the page would show and was not given, until the user
     * [knowsHeldBack]. Of a page that does not show what is kept anyway it is not said.
     */
    val isHeldBack: StateFlow<Boolean> = held.asStateFlow()

    /**
     * Whether nothing is kept of what is typed on the page, since the app has not heard all that it said.
     * It is so until the next page, or until the user [knowsUnheard].
     */
    val isUnheard: StateFlow<Boolean> = unheard.asStateFlow()

    /** Another page is there, or none. It was given what there is, but for what is at [these][without]. */
    fun begins(without: Set<String> = emptySet()) {
        unheard.value = false
        changes {
            isInHand = false
            notGiven = without
        }
    }

    fun takesOver() = changes { isInHand = true }

    /** It has said what is at this [place], which is what counts from now on. */
    fun says(place: String) = changes { notGiven = notGiven - place }

    /** Something that it said never came to the app, and nothing is kept of it any more. */
    fun missed() {
        begins()
        unheard.value = true
    }

    /** The user has read that something is held back. */
    fun knowsHeldBack() = changes { notGiven = emptySet() }

    /** The user has read that nothing is kept of what is typed on this page. */
    fun knowsUnheard() {
        unheard.value = false
    }

    private fun changes(does: () -> Unit) =
        synchronized(changing) {
            does()
            held.value = isInHand && notGiven.isNotEmpty()
        }
}
