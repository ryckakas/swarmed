package dev.kauneckas.swarmed.rust

/** A pairing code, as a host shows it. Whoever has it can answer in the phone's place. */
abstract class Code {
    /**
     * The host that shows the code. By its [Host.id] the app finds the [Phone] that it already has
     * for that host, if any, and pairs with that one.
     */
    abstract val host: Host

    final override fun toString(): String = "Code"
}

/** What came of reading a text as a pairing code. */
sealed interface CodeRead {
    class Read(
        val code: Code,
    ) : CodeRead

    /** It is from a newer Swarmed: the user updates the app. */
    data object Newer : CodeRead

    /** It pairs a browser, and not the phone app. */
    data object ForBrowser : CodeRead

    /** It is no code for the phone app, or a part of it is missing. */
    data object NotOne : CodeRead
}

/** What came of [Phone.pair]. */
sealed interface Pair {
    /**
     * The host knows the phone already, and nobody is asked. The app keeps the code's [Host] in
     * place of the one it had, for the relays it names, and calls [Phone.keep].
     */
    data object Known : Pair

    /** The host's user is being asked. */
    class Asked(
        val pairing: Pairing,
    ) : Pair
}

/**
 * A pairing that waits for the yes of the host's user, while both sides show the same number.
 *
 * It waits and calls again by itself, also while nobody asks for its answer, until it has one or
 * [end] is called. Whatever else the app has the same [Phone] do ends it too. The app holds on to it:
 * one that nobody has any more ends as well, some time later.
 */
interface Pairing {
    /** The number to show. The user says yes on the host only if it shows the same. */
    val number: String

    /** What the host is called. It may be empty. */
    val hostName: String

    /** Waits for the yes. It may be cancelled and asked again: the answer stays. */
    suspend fun answered(): Paired

    /**
     * Has the phone call the host again now, over the network there is. The app calls it when it
     * comes back to the front and when the network changed, as often as there is a reason to: what
     * began a moment ago is left alone. The pairing's time stays as it is.
     */
    fun tryNow()

    /** Ends the wait. From then on [answered] gives [PairFailed.Stopped], if it had no answer. */
    fun end()
}

/** What came of a [Pairing]. */
sealed interface Paired {
    /** The phone is paired. The app keeps the code's [Host] and the key, and calls [Phone.keep]. */
    data object Yes : Paired
}

/**
 * Why the phone was not paired.
 *
 * **None of these makes the app forget a host** that it is paired with, or its key for it.
 */
sealed interface PairFailed :
    Pair,
    Paired {
    /** Another phone has used the code. Only a new code pairs. */
    data object Used : PairFailed

    /** The code's time was over before the phone used it. Only a new code pairs. */
    data object Expired : PairFailed

    /** The number was shown, and nobody said yes or no in time. Only a new code pairs. */
    data object Unanswered : PairFailed

    /** The host's user said no. */
    data object Refused : PairFailed

    /** The pairing was ended on the host, as when a new code was made there. */
    data object Ended : PairFailed

    /**
     * The host refused the call: it does not know the code, or has no room for a moment. So the same
     * code may be tried again, and if it stays that way only a new one pairs.
     */
    data object NotKnown : PairFailed

    /** One side has to be updated first. The same code pairs after that, if it is still valid. */
    data class VersionsDoNotFit(
        val older: Side,
        /** The Swarmed version of the host, as `0.4.41`, or empty if it said none. */
        val hostVersion: String,
    ) : PairFailed

    /**
     * The host said nothing. The same code may be tried again. After the number was shown the user
     * may have said yes all the same, which [Phone.pair] with the same code finds out.
     */
    data class NotReached(
        val how: Unreached,
    ) : PairFailed

    /** The host cannot say now. The same code may be tried again, and finds out as above. */
    data object TryAgain : PairFailed

    /**
     * The app itself ended it, by [Pairing.end], or by whatever else it had the same [Phone] do. If
     * the user said yes meanwhile, [Phone.pair] with the same code finds out.
     */
    data object Stopped : PairFailed
}
