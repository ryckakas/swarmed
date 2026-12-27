package dev.kauneckas.swarmed.page

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/**
 * How much the pages of the app may ask for at once. All of them share it, since the presses of a page
 * that is gone still take their part. It is for one thread at a time.
 *
 * A host has 24 streams for a phone, and iroh may count three as taken for a while. The app's share of
 * the other 21 is below: 12 calls, 4 files, 2 questions after presses, the listing and the events. So
 * one is left for Rust's look at the link, which gives up a good link if it has to wait.
 */
internal class Room {
    private val calls = Semaphore(CALLS)
    private val questions = Semaphore(QUESTIONS)
    private val listing = Mutex()
    private val events = Mutex()
    private var asks = 0
    private var bytes = 0L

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
        fun holds(more: Int): Boolean = takes(more).also { if (it) held += more }

        fun ends() {
            if (over) return
            over = true
            asks--
            bytes -= held
        }
    }

    /** Has [does] deal with [size] bytes of an answer, or gives false if there is no room for them. */
    suspend fun holding(
        size: Int,
        does: suspend () -> Unit,
    ): Boolean {
        if (!takes(size)) return false
        try {
            does()
        } finally {
            bytes -= size
        }
        return true
    }

    private fun takes(more: Int): Boolean {
        val fits = bytes + more <= MOST_HELD
        if (fits) bytes += more
        return fits
    }

    /** Runs a call that is no press, once it is its turn. */
    suspend fun <T> call(does: suspend () -> T): T = calls.withPermit { does() }

    /**
     * Runs a press once it is its turn. If that takes too long it is never run, since the user no
     * longer expects it then, and this gives null.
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

    /** Asks after a press, once it is its turn. The host may hold such a question for minutes. */
    suspend fun <T> question(does: suspend () -> T): T = questions.withPermit { does() }

    suspend fun <T> listing(does: suspend () -> T): T = listing.withLock { does() }

    /** Listens once nobody else does: a host has one stream of events for each phone. */
    suspend fun listening(does: suspend () -> Unit) = events.withLock { does() }

    internal companion object {
        /** How many asks may wait at once, as both sides agreed. */
        const val MOST_ASKS = 256

        /**
         * How many bytes the bodies and the answers that wait may have together: as many as the
         * largest answer that Rust takes (`body` in `crates/phone/src/call.rs`), so that even that
         * one gets through when it is alone.
         */
        const val MOST_HELD = 64L * 1024 * 1024

        /** The host's 16 places for a phone's commands and files, without those of the UI's files. */
        const val CALLS = 16 - Fetching.AT_ONCE
        const val QUESTIONS = 2

        /** As long as the host itself has a call wait for a place, before it refuses it. */
        val LONGEST_WAIT = 10.seconds
    }
}
