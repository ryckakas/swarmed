package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed

/**
 * Where a pairing stands. [Pairer] says so, and the screens draw it and decide nothing.
 *
 * None of these is a data class: some hold the number, a name or a way to the code, and what a data
 * class holds is in its `toString`.
 */
sealed interface Step {
    /** The user is to scan or paste a code. */
    data object Start : Step

    /** Google's scanner is on its way to the phone. */
    data object WaitingForScanner : Step

    /** The host is called, and has said nothing yet. */
    data object Calling : Step

    /** The host's user is asked whether both sides show the same number. */
    class Number(
        val number: String,
        /** What the host calls itself, as it can be shown. It may be empty. */
        val hostName: String,
    ) : Step

    /** It ended without a pairing, or never began. */
    class Over(
        val ending: Ending,
        /** Goes on with the same code, or null if that cannot help. */
        internal val again: (suspend () -> Unit)?,
    ) : Step {
        val canTryAgain: Boolean get() = again != null
    }

    /**
     * The phone is paired, and the user says what the host is to be called. It is kept already, so
     * who leaves here loses nothing.
     */
    class Naming(
        val host: KnownHost,
    ) : Step {
        var name by mutableStateOf(host.name)
        var colour by mutableStateOf(host.colour)

        /** Whether the phone could not keep what was chosen. */
        var notKept by mutableStateOf(false)
    }
}

/** Why there is no pairing. There is a screen for each. */
sealed interface Ending {
    /** The host said so, or was not reached. */
    class NotPaired(
        val why: PairFailed,
        /** Whether the number was shown: then the yes may have been said all the same. */
        val afterNumber: Boolean,
    ) : Ending {
        /** Whether the same code may still pair, or find out about a yes. */
        internal val leavesTheCode: Boolean get() = !why.isFinal()
    }

    /** The phone could not keep a key, so it called nobody. */
    data object KeyNotKept : Ending

    /** The host said yes, and the phone could not keep that. */
    data object YesNotKept : Ending

    /** The text is no code that the app pairs by. */
    enum class BadCode : Ending { Newer, ForBrowser, NotOne }

    /** There was no text to paste. */
    enum class NothingPasted : Ending { Empty, NoText }

    /** Nothing was scanned. */
    sealed interface NoScan : Ending {
        data object DidNotCome : NoScan

        data object NoPlayServices : NoScan

        data object NoCamera : NoScan

        class Failed(
            val number: Int,
        ) : NoScan
    }
}

/** Whether only a new code pairs after this. */
private fun PairFailed.isFinal(): Boolean =
    when (this) {
        is PairFailed.Used,
        is PairFailed.Expired,
        is PairFailed.Unanswered,
        is PairFailed.Refused,
        is PairFailed.Ended,
        -> true

        is PairFailed.NotKnown,
        is PairFailed.VersionsDoNotFit,
        is PairFailed.NotReached,
        is PairFailed.TryAgain,
        is PairFailed.Stopped,
        is Broke,
        -> false
    }
