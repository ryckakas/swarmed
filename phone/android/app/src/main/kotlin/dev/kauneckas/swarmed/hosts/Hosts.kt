package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Phone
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
     * Every host that the phone knows, also one that said that the phone is not paired any more, by
     * name. Which of them is shown changes nothing here. Empty as long as they are being read.
     *
     * It is ahead of [shown]: what that says of how a host stands is in here by then.
     */
    val all: StateFlow<List<KnownHost>>

    /**
     * The names ([HostId.hashed]) of all hosts for which the app may still keep something: of each that
     * has a file, also one that cannot be read, but for those that said that the phone is not paired.
     * Null if the files cannot be listed. That a host cannot be read says nothing of its pairing.
     */
    suspend fun namesInUse(): Set<String>?

    /** What WebView may still have of hosts that the phone has forgotten. */
    val profilesLeft: ProfilesLeft

    /** Makes ready to pair with the host that shows [code]. The key is kept before [Ready.Go]. */
    suspend fun ready(code: Code): Ready

    /**
     * Shows the host that is shown once more, as at a start of the app: its key is read again and a
     * new link is made. It does nothing while the phone is being paired with that host.
     */
    suspend fun tryAgain()

    /** Gives a host the [name] and the [colour] that the user chose. */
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
    /** Another number each time that the phone was paired with it. */
    val pairing: Long = 0,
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
