package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart.UNDISPATCHED
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async

/**
 * Where the presses of a host's pages are made: each goes on to its end, whatever becomes of the page
 * that made it.
 *
 * **None goes out before the disk has what the page said before it** ([DraftsWrites.settles]). The page
 * says there which text it is sending, and by which press. An app that is ended a moment later leaves
 * the next page with that, which then asks what came of the press. Without it that page would take the
 * text for unsent, and the user would send it twice.
 */
internal class Presses(
    /** Goes on when the page has ended. */
    private val app: CoroutineScope,
    private val drafts: KeptDrafts,
) {
    /** Begins at once with what [does] makes, and calls [ends] when that is over. */
    fun <T> makes(
        ends: () -> Unit,
        does: suspend () -> T,
    ): Deferred<T> =
        app.async(start = UNDISPATCHED) {
            try {
                drafts.settles()
                does()
            } finally {
                ends()
            }
        }
}
