package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.consumeEach
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/**
 * When the [disk] is asked to have the [Draft]s of one host as they are [now].
 *
 * **One write waits at most, whoever asks for it:** it takes what there is once it has its turn. So a
 * page that changes something without end does no more to the phone than that.
 */
internal class DraftsWrites(
    private val disk: DraftsDisk,
    /** Where the disk is written. */
    private val scope: CoroutineScope,
    /** For any thread. Who changes it asks for a write only after that. */
    private val now: () -> Map<String, Draft>,
) {
    /** Held while [waiting] is changed, and never while the disk is written. */
    private val asking = Any()

    /** The write that has not had its turn. */
    private var waiting: Write? = null

    /** That something changed which can wait until the [pause] is over. */
    private val changed = Channel<Unit>(Channel.CONFLATED)

    /** What follows the last write. */
    @Volatile
    private var pause: Job? = null

    /** The presses that wait for the disk go on in their order. */
    private val presses = Mutex()

    init {
        scope.launch {
            changed.consumeEach {
                rests()
                asks().join()
            }
        }
    }

    /** Something changed that can wait for [PAUSE] since the last write. */
    fun soon() {
        changed.trySend(Unit)
    }

    /**
     * The write that waits, or a new one. Once it is over the disk was asked for what there is by now.
     * [forPress] says that a press waits for that.
     */
    fun asks(forPress: Boolean = false): Job =
        synchronized(asking) {
            val before = waiting
            if (before != null) {
                before.forPress = before.forPress || forPress
                return before.job
            }
            val next = Write(forPress)
            waiting = next
            next.job = scope.launch { does(next) }
            next.job
        }

    /** Writes it here and now, and returns once that is done. */
    fun atOnce() = does(Write(forPress = false))

    /**
     * Returns once the disk has all that there is by now, or can have nothing of it: then there is no
     * file. With nothing to write it does not wait.
     *
     * It waits [LONGEST_WAIT] at most, as the user has pressed something and wants it done. **There alone
     * a text may be sent while the disk still has it without the page's mark:** if the app is ended
     * before the disk goes on, the next page takes that text for unsent.
     */
    suspend fun settles() {
        // Begun whatever becomes of the wait, so that no text stays without its mark once the disk goes on.
        val writes = if (disk.has(now())) null else asks(forPress = true)
        withTimeoutOrNull(LONGEST_WAIT) { presses.withLock { writes?.join() } }
    }

    private fun does(one: Write) =
        disk.write(wants = { hasTurn(one) }) { pause = scope.launch { delay(PAUSE) } }

    /** What comes from now on is for the next one. */
    private fun hasTurn(one: Write): DraftsDisk.Wanted =
        synchronized(asking) {
            if (waiting === one) waiting = null
            DraftsDisk.Wanted(now(), one.forPress)
        }

    /** Returns once [PAUSE] is over since the last write, whatever that was for. */
    private suspend fun rests() {
        do {
            val last = pause
            last?.join()
        } while (last !== pause)
    }

    /** One write, from when it is asked for. */
    private class Write(
        /** Whether a press waits for it. */
        var forPress: Boolean,
    ) {
        lateinit var job: Job
    }

    companion object {
        /** Between two writes while somebody types. */
        val PAUSE = 2.seconds

        /** How long a press waits for the disk. */
        val LONGEST_WAIT = 5.seconds
    }
}
