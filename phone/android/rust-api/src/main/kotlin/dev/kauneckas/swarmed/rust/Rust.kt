package dev.kauneckas.swarmed.rust

/**
 * The Rust side of the app: how it pairs with a host and reaches it. [loadRust] gives it.
 *
 * - **A failure is a value, not an exception.** What can go wrong is a case of a sealed type, so
 *   that a `when` which forgets one does not compile.
 * - **Two things are thrown all the same.** One is Kotlin's own cancellation. The other is an
 *   [IllegalStateException] from [phone], [Phone.keep] and [PhoneKey.bytes], for a bug of Rust's:
 *   what they give has no case that could be [Broke]. Nothing in them is known to break. It names
 *   the call, and never what Rust said.
 * - **What gives nothing back goes on as if it had been done,** also when it broke: [Phone.close],
 *   [Kept.tryNow], [Kept.rest], [Kept.end], [Pairing.tryNow] and [Pairing.end]. Where it broke stands
 *   in the app's log. So it does for [pushed], which gives something all the same.
 * - **Cancelling a call ends its work in Rust too.** The host may have done by then what was asked.
 * - **No content in any text.** `toString` of what holds a key, an address or the user's words
 *   shows none of it, so that no log can.
 */
interface Rust {
    /** The version of Swarmed that the Rust side was built from. */
    val version: String

    /**
     * How a host that [speaks] these protocol numbers fits this version of the app. The app keeps the
     * numbers and never this, which is another one after an update of the app.
     */
    fun fit(speaks: List<UInt>): Fit

    /** A new key, from the system's random numbers. Never [KeyRead.NotOne]. */
    fun newKey(): KeyRead

    /** The key that [PhoneKey.bytes] gave. */
    fun key(bytes: ByteArray): KeyRead

    /** Reads a pairing code as it was scanned, pasted or typed. */
    fun code(text: String): CodeRead

    /**
     * Reads what a push says, once it is decrypted. One that Rust broke on is
     * [Pushed.SomethingWaits]: the host sent it for a reason, and the user is told no less for a bug.
     */
    fun pushed(decrypted: ByteArray): Pushed

    /** The host with this ID, on whichever of [relays] it is connected to. */
    fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead

    /**
     * The phone, as the one host knows it that has [key]. Nothing opens before it pairs or keeps.
     *
     * The app has one for each host and never a second with the same key, which would cut the first
     * off from the relay.
     */
    fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone
}

/**
 * The secret key by which one host knows the phone.
 *
 * The app keeps it encrypted. The copies made on the way between Rust and Kotlin are not wiped from
 * memory, so [bytes] is for keeping a new key alone.
 */
abstract class PhoneKey {
    /** The secret itself, 32 bytes. */
    abstract fun bytes(): ByteArray

    final override fun toString(): String = "PhoneKey"
}

/** Where a host is found: its ID and its relays. Both are for the app to keep, and shown nowhere. */
abstract class Host {
    /** The host's public key, 32 bytes, by which the app knows the host. */
    abstract val id: ByteArray

    /** The addresses of the relays that the host may be connected to. */
    abstract val relays: List<String>

    final override fun toString(): String = "Host"
}

/** What came of reading a key. */
sealed interface KeyRead {
    class Key(
        val key: PhoneKey,
    ) : KeyRead

    /** The bytes are no key: there are not 32 of them. */
    data object NotOne : KeyRead
}

/** What came of reading where a host is found. */
sealed interface HostRead {
    class Found(
        val host: Host,
    ) : HostRead

    /** The ID is no public key. */
    data object BadId : HostRead

    /** The address of a relay is not one that the phone connects to: anything but `https`. */
    data object BadRelay : HostRead

    /** There is no relay to look for the host at. */
    data object NoRelay : HostRead
}

/**
 * Rust broke off with a bug of its own, or the border to it did. The app lives on, and nothing says
 * that the next call breaks too.
 *
 * It is a case of every type that says how something went. What was asked for may be done or not: for
 * a press it means what [AskFailed.NoAnswer] means. It never makes the app forget a host.
 */
data class Broke(
    /**
     * Where, for whoever mends it: the file and the line in Rust, such as `kept.rs:88`, the file
     * alone for what goes on by itself, such as a link that is kept, or the call that broke. Never
     * what Rust said of it, which could hold an address.
     */
    val place: String,
) : KeyRead,
    HostRead,
    CodeRead,
    PairFailed,
    AskFailed,
    CameOf,
    Standing,
    RelaysTold,
    Unpaired,
    Fit
