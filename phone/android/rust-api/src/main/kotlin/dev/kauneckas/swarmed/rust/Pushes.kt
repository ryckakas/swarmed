package dev.kauneckas.swarmed.rust

/**
 * What the app asks one host about its notices, over the link that is kept to it. The host sends them
 * as **pushes**: messages that Google's push service hands to the phone while the app is closed or
 * locked.
 *
 * All of it may be asked again: the same registration changes nothing, and what has ended is ended.
 * Only [pushStanding] waits up to half a minute for a link. The others are [AskFailed.NotSent] at once
 * without one.
 */
interface Pushes {
    /** How notices stand on the host for this phone. The app asks it on each new link. */
    suspend fun pushStanding(): PushStood

    /**
     * Tells the host where and how this phone gets its pushes, in place of what it was told before.
     *
     * [AskFailed.Refused] with the status 409 says that notices stand otherwise by now: they are off,
     * or the host has another key than [PushRegistration.signer]. The app then asks [pushStanding]
     * again, since the same registration would be refused again.
     */
    suspend fun pushRegister(to: PushRegistration): PushDone

    /** Has the host forget where this phone gets its pushes, and send it none. */
    suspend fun pushEnd(): PushDone

    /** Has the host send a sample. It may take half a minute, since the host waits for Google. */
    suspend fun pushTry(): PushTried
}

/** What came of [Pushes.pushStanding]. */
sealed interface PushStood {
    /** The host said how notices stand. */
    class Stands(
        /** Whether they are turned on there. While they are not, the app has nothing to do. */
        val on: Boolean,
        /**
         * The public half of the key that the host signs its pushes with, as base64url without
         * padding, or null while notices are off there. The app gets an address for this key alone,
         * and another one once the host has another key.
         */
        val key: String?,
        /**
         * Whether the host has an address of this phone's that works, as far as it knows. If not, and
         * the host was told one that the app has not ended since, **that address is dead:** the app
         * gives it up and gets another.
         */
        val registered: Boolean,
    ) : PushStood {
        override fun toString(): String = "Stands(on=$on, registered=$registered)"
    }
}

/** What came of [Pushes.pushRegister] and [Pushes.pushEnd]. */
sealed interface PushDone {
    /** The host did it. */
    data object Done : PushDone
}

/** What came of [Pushes.pushTry]. */
sealed interface PushTried {
    /** Google took the sample, and hands it to the phone. */
    data object Sent : PushTried

    /** Google does not know the phone's address any more. The app gives it up and gets another. */
    data object Gone : PushTried

    /** The host did not reach Google, or that did not take it now. The user may try again. */
    data object NotReached : PushTried

    /** Nobody can say whether a sample comes: this version does not know what the host answered. */
    data object Unknown : PushTried
}

/** Why a host did not do what it was asked about notices. */
sealed interface PushFailed :
    PushStood,
    PushDone,
    PushTried {
    /** The host is from before there were notices for a closed app: its Swarmed has to be updated. */
    data object TooOld : PushFailed

    /**
     * There is no answer, or the host refused, and [why] says whether it was done. [Broke] is among
     * the reasons, also for a [PushRegistration] with a key or a secret that is none: that one was
     * not sent, and would break again.
     */
    class Asked(
        val why: AskFailed,
    ) : PushFailed {
        override fun toString(): String = "Asked($why)"
    }
}

/**
 * Where and how the phone gets its pushes from one host.
 *
 * **The address, the key and the secret are kept secret.** Whoever has these three and the host's
 * signing key, of which [signer] is the public half, can show notices on this phone.
 */
class PushRegistration(
    /** Where the host sends them, as Google gave it to the phone. */
    val address: String,
    /** The host's key that the phone got the address for, as [PushStood.Stands.key] had it. */
    val signer: String,
    /**
     * The public half of the key that they are encrypted for: a point on P-256 written whole, 65
     * bytes, as base64url without padding.
     */
    val key: String,
    /** What the phone made up beside the key: 16 bytes, as base64url without padding. */
    val secret: String,
    /** The kinds that the user turned off on this phone, which the host then does not send. */
    val off: Set<WaitingKind>,
) {
    override fun toString(): String = "PushRegistration"
}

/** Why a session waits for the user, the most pressing first. */
enum class WaitingKind {
    /** It asks for a decision. */
    NeedsYou,

    /** Its agent stopped with an error. */
    Failed,

    /** Its agent has finished, and nobody has looked at the answer yet. */
    Finished,
}

/** What a push says, once it is decrypted. */
sealed interface Pushed {
    /**
     * All that waits on the host, in place of what it said before. So a notice whose session is not
     * in it goes, and one without any session takes away every notice of the host's.
     */
    class Waits(
        /** The newest push has the highest. One whose number is not higher came late: it is dropped. */
        val number: Long,
        /** The sessions that wait, the most pressing first. */
        val waits: List<Waiting>,
        /** How many more wait, for which there was no room. */
        val more: Long,
    ) : Pushed {
        override fun toString(): String = "Waits(${waits.size})"
    }

    /** The sample that the user asked for. */
    data object Sample : Pushed

    /**
     * The host's user has revoked this phone, so it is not paired any more. It is the last that comes from
     * there, and may come late: after the phone was paired with that host anew.
     */
    data object NotPaired : Pushed

    /** Something waits on the host, and nobody can tell what. The app says just that. */
    data object SomethingWaits : Pushed

    /** Something that this version knows nothing of. The app does nothing. */
    data object Unknown : Pushed
}

/**
 * One wait of a session. The same one is the same notice, and any other is a new one: that the user
 * looks at the session on the host changes nothing here.
 */
data class Wait(
    /** The session, by its number on the host. */
    val session: Long,
    val kind: WaitingKind,
    /** When it came to wait in this way, in seconds since 1970. */
    val since: Long,
)

/**
 * A session that waits for the user, with what its notice says.
 *
 * **The names are somebody else's words:** an agent may have chosen one. Each is one line, may be
 * empty, and is shown as text and nothing else.
 */
class Waiting(
    val wait: Wait,
    val title: String,
    /** The name of its repository, or null for a chat, which has none. */
    val repository: String?,
    /** The name of its task, or of the chat. */
    val task: String,
    /** Whether the user has seen in the app that it waits. Its notice then comes without a sound. */
    val quiet: Boolean,
) {
    override fun toString(): String = "Waiting($wait)"
}
