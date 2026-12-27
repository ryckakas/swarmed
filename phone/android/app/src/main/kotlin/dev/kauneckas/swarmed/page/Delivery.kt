package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update

/**
 * One answer on its way to the page. **Nothing else knows how an answer gets there,** so that it can
 * go another way.
 *
 * Only so many pieces are under way. For any more this waits until the page's reader took one.
 */
internal class Delivery(
    private val id: Long,
    private val post: (String) -> Unit,
) {
    private val underWay = MutableStateFlow(0L)
    private var begun = false

    /** The page's reader took so many [pieces], one at least. That it took more than came is wrong. */
    fun took(pieces: Long) = underWay.update { (it - pieces).coerceAtLeast(0) }

    /** Returns once all of it is under way. */
    suspend fun whole(answer: Answer) {
        begins(answer.status, answer.headers)
        answer.body.inPieces { text, last -> sends(text, last) }
    }

    /**
     * Sends one line of the events, and returns only once there is room for the next. So whoever waits
     * for this collects no more of them, and it is the host that falls behind and leaves some out.
     */
    suspend fun line(json: String) {
        if (!begun) begins(OK, EVENTS)
        // One unit is left for the end of the line.
        json.inPieces(PIECE - 1) { text, last -> sends(if (last) "$text\n" else text, false) }
        room()
    }

    /** The events are over, and [why] if the link said so. */
    suspend fun ends(why: AskFailed?) {
        when {
            !begun && why is AskFailed.Refused -> whole(refused(why.status, why.error))
            !begun || why != null -> fails()
            else -> sends("", last = true)
        }
    }

    fun fails() = post(AppSays.failed(id))

    private fun begins(
        status: Int,
        headers: Map<String, String>,
    ) {
        begun = true
        post(AppSays.answer(id, status, headers))
    }

    private suspend fun sends(
        text: String,
        last: Boolean,
    ) {
        room()
        underWay.update { it + 1 }
        post(AppSays.piece(id, text, last))
    }

    private suspend fun room() {
        underWay.first { it < MOST_UNDER_WAY }
    }

    companion object {
        /** How many pieces of one answer are under way at most, as both sides agreed. */
        const val MOST_UNDER_WAY = 8
        private const val OK = 200

        /** As the host's own, which Rust does not pass on. */
        private val EVENTS =
            mapOf("Cache-Control" to "no-store", "Content-Type" to "application/x-ndjson")
    }
}
