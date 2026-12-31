package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.atomic.AtomicLong
import kotlin.time.Duration.Companion.seconds

/**
 * How much the page of one host may ask for at once. Whatever is loaded for that host shares it, one
 * load after the other, since the presses of one that is gone still take their part. No other host's
 * page does: what one waits for never holds up another. But for the [Memory], which is the app's, and
 * for what [view] and a [Place] do, it is for one thread at a time.
 *
 * A host has 24 streams for a phone, and iroh may count three as taken for a while. The app's share of
 * the other 21 is below: 10 calls, 2 documents for frames, 4 files, 2 questions after presses, the
 * listing and the events. So one is left for Rust's look at the link, which gives up a good link if it
 * has to wait.
 */
internal class Room(
    private val memory: Memory,
) {
    private val calls = Semaphore(CALLS)
    private val views = Semaphore(VIEWS)
    private val questions = Semaphore(QUESTIONS)
    private val listing = Mutex()
    private val events = Mutex()
    private var asks = 0

    /** A share for one ask, or null if there are too many. */
    fun share(): Share? = if (asks < MOST_ASKS) Share() else null

    /** What one ask holds until the link is done with it. */
    inner class Share {
        private var held = 0L
        private var over = false

        init {
            asks++
        }

        /** Whether there is room for [more] bytes of its body, which are held then. */
        fun holds(more: Int): Boolean = memory.takes(more).also { if (it) held += more }

        fun ends() {
            if (over) return
            over = true
            asks--
            memory.gets(held)
        }
    }

    /**
     * What one answer holds, from when it is copied until the page has it. To be ended by whoever
     * wants the answer. It may still come after that, as a press goes on without its page: then it is
     * dropped.
     */
    inner class Place {
        private var held = 0L
        private var over = false

        /** Runs what asks the host, with how many bytes the answer may have. */
        suspend fun ask(asks: suspend (atMost: Long) -> Asked): Asked =
            withContext(memory.copies) {
                val asked = asks(memory.left())
                val fits = asked !is Asked.Answered || holds(asked.answer.body.size)
                if (fits) asked else AskFailed.TooLarge
            }

        /**
         * Runs what asks after a press, and gives what the page gets for it. That is written in here,
         * since it has the whole answer once more.
         */
        suspend fun cameOf(asks: suspend () -> CameOf): Answer? =
            withContext(memory.copies) {
                val came = asks()
                when {
                    came is CameOf.Done && !holds(came.answer.body.size) -> {
                        answerTo(CameOf.TooLarge)
                    }

                    // Not as too large, which would say that the press was done.
                    came is CameOf.Refused && !holds(came.error.length) -> {
                        null
                    }

                    else -> {
                        answerTo(came)
                    }
                }
            }

        @Synchronized
        fun ends() {
            over = true
            memory.gets(held)
            held = 0
        }

        /** Whether there is room for [size] bytes. For a [SMALL] answer there always is. */
        @Synchronized
        private fun holds(size: Int): Boolean {
            val fits = !over && memory.takes(size, anyway = size <= SMALL)
            if (fits) held += size
            return fits
        }
    }

    /** Runs a call that is no press, once it is its turn. */
    suspend fun <T> call(does: suspend () -> T): T = calls.withPermit { does() }

    /**
     * Runs a press once it is its turn, as [call] does. If that takes too long it is never run, since
     * the user no longer expects it then, and this gives null.
     */
    suspend fun <T : Any> press(does: suspend () -> T): T? {
        var turn = false
        try {
            // Noted in there, since the time can be over just as the turn comes.
            withTimeoutOrNull(LONGEST_WAIT) {
                calls.acquire()
                turn = true
            }
            return if (turn) does() else null
        } finally {
            if (turn) calls.release()
        }
    }

    /**
     * Asks for a document for a frame, once it is its turn: each in the order in which it was asked
     * for. From then on it has [LONGEST_VIEW], and gives null after that. It is for any thread.
     */
    suspend fun <T : Any> view(does: suspend () -> T?): T? =
        views.withPermit { withTimeoutOrNull(LONGEST_VIEW) { does() } }

    /** Asks after a press, once it is its turn. The host may hold such a question for minutes. */
    suspend fun <T> question(does: suspend () -> T): T = questions.withPermit { does() }

    /** Runs what asks for the listing, one at a time. */
    suspend fun <T> listing(does: suspend () -> T): T = listing.withLock { does() }

    /** Listens once nobody else does: a host has one stream of events for each phone. */
    suspend fun listening(does: suspend () -> Unit) = events.withLock { does() }

    internal companion object {
        /** How many asks may wait at once, as both sides agreed. */
        const val MOST_ASKS = 256

        /**
         * As many bytes as the largest answer that Rust takes (`body` in `crates/phone/src/call.rs`),
         * so that even that one gets through when it is alone, where the phone has the memory for it.
         */
        const val MOST_HELD = 64L * 1024 * 1024
        private const val OF_THE_HEAP = 4

        /**
         * How many bytes an answer may always have, however much there is already: enough for the words
         * of a refusal. All [MOST_ASKS] together have 4 MB of it at most.
         */
        const val SMALL = 16L * 1024

        /**
         * How many bytes the bodies and the answers that wait may have together, in an app that Android
         * gives a [heap] of so many. That is as little as 128 MB on some phones, and an app that wants
         * more than it gets is ended. A quarter leaves room for what is read and written beside them.
         */
        fun mostHeld(heap: Long): Long = minOf(heap / OF_THE_HEAP, MOST_HELD)

        /** How many documents for frames are under way at once. The others wait for their turn. */
        const val VIEWS = 2

        /**
         * The host's 16 places for a phone's commands, files and documents, without those of the UI's
         * files and of the documents.
         */
        const val CALLS = 16 - Fetching.AT_ONCE - VIEWS
        const val QUESTIONS = 2

        /** After this long the page says that a document did not come, and the user can have it anew. */
        val LONGEST_VIEW = 10.seconds

        /** As long as the host itself has a call wait for a place, before it refuses it. */
        val LONGEST_WAIT = 10.seconds
    }
}

/**
 * How much of the app's memory the pages of all hosts may take together.
 *
 * What an answer has is the app's memory from when Rust hands it over. So each is asked for with what
 * is [left] by then, and a larger one ends in Rust. Of several that are asked for at once each may
 * have all of that. So what came is looked at once more, and may still be too much then.
 *
 * **There is never more in memory than fits in here, and one answer.** The thread of the pages may be
 * busy while many answers come. So it is not what counts them: each is counted, or dropped, right
 * where it was copied, before the next one is.
 */
internal class Memory(
    /** How many bytes the bodies and the answers that wait may have together: see [Room.mostHeld]. */
    private val most: Long,
    /** Where the link copies what came, one at a time. */
    val copies: CoroutineDispatcher,
) {
    private val bytes = AtomicLong()

    /** Whether there is room for [more] bytes, which are taken then. With [anyway] there always is. */
    fun takes(
        more: Int,
        anyway: Boolean = false,
    ): Boolean {
        val before = bytes.getAndUpdate { if (anyway || it + more <= most) it + more else it }
        return anyway || before + more <= most
    }

    /** Gets so many [back]. */
    fun gets(back: Long) {
        bytes.addAndGet(-back)
    }

    /** How many bytes an answer may have that is asked for now. */
    fun left(): Long = maxOf(most - bytes.get(), Room.SMALL)
}
