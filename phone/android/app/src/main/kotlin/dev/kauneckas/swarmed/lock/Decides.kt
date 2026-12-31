package dev.kauneckas.swarmed.lock

import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes

/**
 * How long the app stays open once it is out of sight, and how long a proof counts, the phone's own
 * unlock among them.
 */
internal val COUNTS_FOR = 5.minutes

/** What a look at the app's key for the lock says ([UnlockKey]). */
internal enum class KeySays {
    /** The phone was unlocked, or a proof given, not longer ago than [COUNTS_FOR]. */
    Usable,

    /** It was longer ago, or by something that Android opens no key for, such as a weaker face unlock. */
    NotProven,

    /**
     * There was none that works, so there is a new one. That one may be usable at once, but nobody can
     * tell what became of the old one: the phone's screen lock may be another by now. So the app asks.
     */
    MadeAnew,

    /** Android did not say, or not in time. */
    CannotTell,
}

/** All that [decide] goes by. Null is what nobody knows yet, or could not find out. */
internal data class Known(
    /** Whether the user has the lock on. */
    val isOn: Boolean?,
    /** Whether Android says that the phone has a screen lock. */
    val hasScreenLock: Boolean?,
    /** For how long the app was not open, or how long ago a proof was given, whichever is less. */
    val sinceOpen: Duration?,
    /** What the key said, or null as long as nobody has looked. */
    val key: KeySays?,
)

internal enum class Decision {
    Open,

    /** Closed, and whether it has to ask is not known yet. */
    Looks,

    /** Closed until there is a proof. */
    Asks,
}

/**
 * Whether the app is open to whoever holds the phone. This is the whole rule, and nothing else decides
 * it: the first line that fits counts. **What nobody can tell never opens it.**
 */
internal fun decide(known: Known): Decision =
    when {
        known.isOn == false -> Decision.Open

        // There is nothing that Android could ask for. The app says what that means instead.
        known.hasScreenLock == false -> Decision.Open

        known.sinceOpen.stillCounts() -> Decision.Open

        known.key == KeySays.Usable -> Decision.Open

        known.key == null -> Decision.Looks

        else -> Decision.Asks
    }

/**
 * Whether what was so long ago still counts. It is a time by the clock that runs on while the phone
 * sleeps. That one never goes back, so less than nothing is a mistake, and counts for nothing.
 */
internal fun Duration?.stillCounts(): Boolean = this != null && this in Duration.ZERO..COUNTS_FOR
