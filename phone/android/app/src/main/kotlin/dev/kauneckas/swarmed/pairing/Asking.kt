package dev.kauneckas.swarmed.pairing

import dev.kauneckas.swarmed.hosts.Attempt
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.shownName
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import dev.kauneckas.swarmed.rust.Pairing
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext

/** Asks one host to pair, by one code, and ends [attempt] in exactly one way. */
internal class Asking(
    private val attempt: Attempt,
    private val code: Code,
    private val phoneName: String,
    /** Asks once more with the same code. */
    private val again: suspend () -> Unit,
    /** Called with each step that the user is to see. */
    private val shows: (Step?) -> Unit,
) {
    private var pairing: Pairing? = null

    /**
     * Ends the wait for the yes, after which [run] ends by itself. A yes that came first still
     * counts. It gives false if nobody waits, as before the number came: then [run] is cancelled.
     */
    fun end(): Boolean {
        val waiting = pairing ?: return false
        waiting.end()
        return true
    }

    /** Has the phone call at once while it waits for the yes. Before that it is calling anyway. */
    fun tryNow() {
        pairing?.tryNow()
    }

    suspend fun run() {
        // What it ends as when it is cancelled, or breaks off with a bug.
        var ending: Ending.NotPaired? = Ending.NotPaired(PairFailed.Stopped, afterNumber = false)
        val own = currentCoroutineContext()
        try {
            own.ensureActive()
            ending = ask()
            own.ensureActive()
            // Before the phone is let go of, which may wait a moment for the host.
            if (ending != null) shows(Step.Over(ending, again.takeIf { ending.leavesTheCode }))
        } finally {
            val why = ending?.why
            withContext(NonCancellable) {
                if (why != null) {
                    letGo(why)
                } else {
                    val next = keep()
                    if (own.isActive) shows(next)
                }
            }
        }
    }

    /** Gives null once the phone is paired. */
    private suspend fun ask(): Ending.NotPaired? =
        when (val came = attempt.phone.pair(code, phoneName)) {
            is Pair.Known -> null
            is Pair.Asked -> waitFor(came.pairing)
            is PairFailed -> Ending.NotPaired(came, afterNumber = false)
        }

    private suspend fun waitFor(asked: Pairing): Ending.NotPaired? {
        pairing = asked
        attempt.numberCame(asked.hostName)
        shows(Step.Number(asked.number, shownName(asked.hostName)))
        return when (val answer = asked.answered()) {
            is Paired.Yes -> null
            is PairFailed -> Ending.NotPaired(answer, afterNumber = true).also { pairing = null }
        }
    }

    /** Keeps the host as paired. One that was there before has its name and its colour already. */
    private suspend fun keep(): Step? =
        when (val saved = attempt.paired()) {
            is Saved.Yes -> if (attempt.known == null) Step.Naming(saved.host) else null
            is Saved.Not -> Step.Over(Ending.YesNotKept, again)
        }

    /**
     * The phone first: once the attempt has failed, the same phone may keep the link to its host
     * again, which closing it would end.
     */
    private suspend fun letGo(why: PairFailed) {
        attempt.phone.close()
        attempt.failed(why)
    }
}
