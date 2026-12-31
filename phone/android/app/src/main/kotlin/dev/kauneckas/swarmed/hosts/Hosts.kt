package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.BeforeTheProof
import dev.kauneckas.swarmed.notices.CallsAtRest
import dev.kauneckas.swarmed.notices.NoticesOfHosts
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Pushes
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.security.MessageDigest

/**
 * The hosts that the phone is paired with, or is being paired with, and the one whose link is up.
 *
 * Nothing here says what the user reads: the screens have the words.
 */
interface Hosts {
    /** What the app shows while it pairs with nobody. */
    val shown: StateFlow<Shown>

    /**
     * Every host that the phone knows, by name: also one that said that the phone is not paired any
     * more, but none that the user removed. Which of them is shown changes nothing here. Empty as long
     * as they are being read.
     *
     * It is ahead of [shown]: what that says of how a host stands is in here by then. What a host said
     * of its version is in here alone, and a moment after the link came up.
     */
    val all: StateFlow<List<KnownHost>>

    /**
     * The names ([HostId.hashed]) of all hosts for which the app may still keep something: of each that
     * has a file, also one that cannot be read, but for those that said that the phone is not paired and
     * those that the user removed. Null if the files cannot be listed. That a host cannot be read says
     * nothing of its pairing.
     */
    suspend fun namesInUse(): Set<String>?

    /** What WebView may still have of hosts that the phone has forgotten. */
    val profilesLeft: ProfilesLeft

    /**
     * Makes ready to pair with the host that shows [code]. The key is kept before [Ready.Go].
     *
     * [mayLoseOthers] is the user's yes to losing the pairings with all other hosts, for this one call.
     * Only after [Ready.KeyNotFound] is there a reason to ask for it.
     */
    suspend fun ready(
        code: Code,
        mayLoseOthers: Boolean = false,
    ): Ready

    /**
     * Shows the host that is shown once more, as at a start of the app: its key is read again and a
     * new link is made. It does nothing while the phone is being paired with that host.
     */
    suspend fun tryAgain()

    /**
     * Shows this [host] in place of the one that is shown, and keeps its link in place of the other's.
     * It does nothing for the one that is shown already, nor for one that the phone is not paired with.
     *
     * A disk that is full does not stop it. Only the next start may show the host before then.
     */
    suspend fun show(host: HostId)

    /**
     * Has the phone forget this [host], as the user asks for, and says whether it has it no more. With
     * that the phone's key is gone, and another host is shown if this one was: the one that the app would
     * show at a start. The host is asked after that to take the phone off its list ([removed]).
     *
     * If not, the disk did not take it: everything is as before, and the host was asked nothing. While
     * the phone is being paired with that host this waits for the end of that, whatever it is.
     */
    suspend fun unpair(host: HostId): Boolean

    /**
     * A push for this [instance] of the [host] says that the phone is not paired with it any more. The
     * phone forgets the host by that, as by the same word over the link that is kept. But if the instance
     * is over by now, the push says nothing of how things stand: the phone may be paired anew since.
     *
     * If the disk does not take it, the host is as before, and is forgotten once the disk does.
     */
    suspend fun notPaired(
        host: HostId,
        instance: String,
    )

    /** The hosts that the user removed, as long as there is something to tell of them. */
    val removed: RemovedHosts

    /**
     * What is kept for the notices of the hosts. It goes with the rest of a host that is forgotten, but
     * for what the push service has still to hear of it.
     */
    val notices: NoticesOfHosts

    /** The one call to a host while nobody has the app before them. */
    @BeforeTheProof
    val atRest: CallsAtRest

    /** Gives a host that the phone knows the [name] and the [colour] that the user chose. */
    suspend fun describe(
        host: HostId,
        name: String,
        colour: HostColour,
    ): Saved
}

/**
 * The profiles in WebView of hosts that are forgotten. Their names are kept until they are gone, since
 * WebView deletes none in a process that has used it.
 */
interface ProfilesLeft {
    /** The names of those that are still to be deleted. No host that is paired has its page in one. */
    suspend fun names(): Set<String>

    /** Notes that WebView has none of [names] any more. */
    suspend fun areGone(names: Set<String>)
}

/**
 * The hosts that the user removed from the phone and that may still have it on their list of paired
 * devices. What is there lets nobody in, since the phone has no key for it any more. But only the user
 * can take it off that list.
 */
interface RemovedHosts {
    /**
     * By name. A host is in there until it said that the phone is off its list, the user has read of it,
     * or the phone is paired with it anew: also after another start of the app. What the host says is
     * not enough where a try to pair with it was open, to which its user may have said yes unheard.
     */
    val now: StateFlow<List<RemovedHost>>

    /** The user has read that this [host] may still list the phone. */
    suspend fun isRead(host: HostId)
}

/** A host that the user removed from the phone. */
data class RemovedHost(
    val id: HostId,
    val name: String,
    val colour: HostColour,
    /** Whether it is asked just now to take the phone off its list. There is nothing to tell yet. */
    val isAsked: Boolean,
) {
    override fun toString(): String = "RemovedHost"
}

/** What [Hosts] has to show. */
sealed interface Shown {
    /** What is kept is still being read. */
    data object Loading : Shown

    /** The phone is paired with no host. */
    data object Nobody : Shown

    /** One host, with how its link stands: null before anything is known of that. */
    class OnHost(
        val host: KnownHost,
        val link: StateFlow<Standing?>,
        /** What a page may ask of the host over this link. */
        val asks: MayAsk = NoLink,
        /** When a link to the host was last seen to be up, in milliseconds since 1970, or null. */
        val answered: StateFlow<Long?> = MutableStateFlow(null),
        /** What the app itself asks of the host about notices over this link, or null without one. */
        val pushes: Pushes? = null,
    ) : Shown

    /** One host, whose key cannot be read. Nothing was deleted: it may be read later, or never. */
    class KeyUnreadable(
        val host: KnownHost,
    ) : Shown
}

/** A host that the phone is paired with, or was until its user revoked the phone. */
data class KnownHost(
    val id: HostId,
    /** What the user calls it. Empty if neither they nor the host gave it a name. */
    val name: String,
    val colour: HostColour,
    val stands: Stands,
    /** The profile of WebView's that its page is in. A host that is paired anew has a new one. */
    val profile: String = id.hashed(),
    /**
     * Another number each time that the phone was paired with it, and else always the same as long as the
     * app runs.
     */
    val pairing: Long = 0,
    /** What it said of its version last, or null if this app never heard it. */
    val said: HostSaid? = null,
    /**
     * When it was reached last, in milliseconds since 1970, or null. While a link to it is up that is
     * when that came up.
     */
    val reached: Long? = null,
) {
    override fun toString(): String = "KnownHost($stands)"
}

/** How the phone has a host. */
enum class Stands {
    Paired,

    /**
     * The host said that the phone is not paired any more, and the phone has forgotten all of it but
     * what is in [KnownHost].
     */
    NotPaired,

    /**
     * The same, but the phone has a key for the host all the same: that of a pairing with it of which
     * nobody knows yet what became.
     */
    AskedAnew,
}

/** A host's public key, by which the app tells it from others. It is shown nowhere. */
class HostId(
    bytes: ByteArray,
) {
    private val bytes = bytes.copyOf()

    /** The 32 bytes themselves. */
    fun bytes(): ByteArray = bytes.copyOf()

    override fun equals(other: Any?): Boolean = other is HostId && bytes.contentEquals(other.bytes)

    override fun hashCode(): Int = bytes.contentHashCode()

    override fun toString(): String = "HostId"

    /**
     * The name of whatever the app keeps for this host alone. It does not say which host it is, since
     * a path stands in the texts of exceptions and in Android's own logs.
     */
    internal fun hashed(): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
}

/** What came of [Hosts.ready]. */
sealed interface Ready {
    class Go(
        val attempt: Attempt,
    ) : Ready

    /** The phone could not keep a key. The code is not used yet. */
    data object KeyNotKept : Ready

    /**
     * The phone did not find the key that encrypts those of all hosts. It may be found a moment later, or
     * after a restart of the phone. To make another could cost other hosts theirs, so nothing was changed.
     * The code is not used yet.
     */
    data object KeyNotFound : Ready

    /** Something broke in Rust. The code is not used yet. */
    class Bug(
        val broke: Broke,
    ) : Ready
}

/** One try to pair with one host. Exactly one of [paired] and [failed] ends it. */
interface Attempt {
    /** The phone to pair with, the only one there is for this host. */
    val phone: Phone

    /** The host, if the app has it already, also when it says that the phone is not paired. */
    val known: KnownHost?

    /** Notes that the number came, and what the host calls itself. */
    suspend fun numberCame(hostName: String)

    /** After Pair.Known or Paired.Yes: keeps the host as paired, shows it and keeps its link. */
    suspend fun paired(): Saved

    /** After any other ending, the user's own stop too. No host is lost by it. */
    suspend fun failed(why: PairFailed)
}

/** Whether something is on the phone's disk now. */
sealed interface Saved {
    class Yes(
        val host: KnownHost,
    ) : Saved

    /** It is not, and what was there before still is. The same may be tried again. */
    data object Not : Saved
}
