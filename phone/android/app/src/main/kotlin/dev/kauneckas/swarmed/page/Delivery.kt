package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update

/**
 * One answer on its way to the page. Nothing else knows how it is cut and when it goes. It is for one
 * thread at a time.
 *
 * - **Only so many pieces are under way.** For any more this waits until the page's reader took one.
 * - **Lines of the events go together.** One that comes alone goes at once. Those that come while the
 *   page has not taken all before them gather in one piece, since a message for each is too slow on a
 *   slow phone when a thousand come at once. It is the same when Android's main thread is busy: then
 *   nothing comes from the page either.
 */
internal class Delivery(
    private val id: Long,
    private val post: (String) -> Unit,
) {
    private val underWay = MutableStateFlow(0L)
    private var begun = false

    /** The lines that gather. */
    private val waiting = Packed()

    /** The page's reader took so many [pieces], one at least. That it took more than came is wrong. */
    fun took(pieces: Long) {
        underWay.update { (it - pieces).coerceAtLeast(0) }
        goesIfAllIsTaken()
    }

    /** Returns once all of it is under way. */
    suspend fun whole(answer: Answer) {
        begins(answer.status, answer.headers)
        answer.body.inPieces { text, last ->
            room()
            goes(text, last)
        }
    }

    /**
     * Takes one line of the events, and returns only once less than a full piece waits. So whoever
     * waits for this collects no more of them, and it is the host that falls behind and leaves some
     * out.
     */
    suspend fun line(json: String) {
        if (!begun) begins(OK, EVENTS)
        gathers(json)
        gathers("\n")
        if (waiting.isFull) leaves() else goesIfAllIsTaken()
    }

    /** The events are over, and [why] if the link said so. The page still gets the lines before. */
    suspend fun ends(why: AskFailed?) {
        when {
            !begun && why is AskFailed.Refused -> {
                whole(refused(why.status, why.error))
            }

            begun && why == null -> {
                room()
                goes(waiting.taken(), last = true)
            }

            else -> {
                leaves()
                fails()
            }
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

    /** Puts [text] to what waits. A long one leaves in full pieces as it goes in. */
    private suspend fun gathers(text: String) {
        var from = 0
        while (from < text.length) {
            from = waiting.takes(text, from)
            if (from < text.length) leaves()
        }
    }

    /** Has what waits leave as soon as there is room, which may be while this waits for that. */
    private suspend fun leaves() {
        if (waiting.isEmpty) return
        room()
        if (!waiting.isEmpty) goes(waiting.taken(), last = false)
    }

    private fun goesIfAllIsTaken() {
        if (underWay.value == 0L && !waiting.isEmpty) goes(waiting.taken(), last = false)
    }

    private fun goes(
        text: String,
        last: Boolean,
    ) {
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
