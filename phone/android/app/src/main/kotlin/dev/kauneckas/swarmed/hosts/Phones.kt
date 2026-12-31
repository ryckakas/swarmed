package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Rust

/**
 * The one phone for each host. A second with the same key would cut the first off from the relay, so
 * one that was made is used again, and one by another key is closed first. It is for one at a time.
 */
internal class Phones(
    val rust: Rust,
    private val safe: KeySafe,
    private val appVersion: String,
) {
    private val made = mutableMapOf<HostId, PhoneFor.One>()

    /** The phone whose encrypted key is [sealed]. */
    suspend fun by(
        id: HostId,
        sealed: ByteArray?,
    ): PhoneFor {
        val there = made[id]
        return when {
            sealed == null -> PhoneFor.None
            there != null && there.sealed.contentEquals(sealed) -> there
            else -> read(id, sealed)
        }
    }

    /**
     * Another link by the phone of a host, which begins at rest, or null if there can be none: its key
     * cannot be read, or this version does not know such a host. It ends what the phone did before.
     */
    suspend fun keepsAtRest(entry: Entry): Kept? {
        val host = rust.host(entry.id.bytes(), entry.relays) as? HostRead.Found
        val by = host?.let { by(entry.id, entry.key) } as? PhoneFor.One
        return by?.phone?.keep(host.host, atRest = true)
    }

    private suspend fun read(
        id: HostId,
        sealed: ByteArray,
    ): PhoneFor {
        val secret = safe.open(sealed, id.bytes()) ?: return PhoneFor.None
        val read = rust.key(secret)
        secret.fill(0)
        return when (read) {
            is KeyRead.Key -> make(id, sealed, read.key)
            is KeyRead.NotOne -> PhoneFor.None
            is Broke -> PhoneFor.Bug(read)
        }
    }

    /**
     * The phone to pair with the host [id]: by the key that the host knows, by that of an earlier try,
     * or by a new one. [keep] puts the encrypted key of the try on the disk, and says whether it did.
     *
     * [mayMakeKey] says whether the key in the Keystore, which encrypts those of all hosts, may be made
     * where it is not found. It may be there all the same before Android 12, and to make another costs
     * every other host its own ([AndroidKeySafe]). So where one has a key to lose this is only so once the
     * user said yes to that. Else nothing is made or kept, and [PhoneFor.KeyNotFound] says so.
     */
    suspend fun toPair(
        id: HostId,
        entry: Entry,
        mayMakeKey: Boolean,
        keep: (ByteArray) -> Boolean,
    ): PhoneFor {
        val known = by(id, entry.key)
        if (known !is PhoneFor.None) return known

        val asked = by(id, entry.askedKey)
        // That it cannot be noted when this try began takes nothing from the key, which is kept.
        if (asked is PhoneFor.One) keep(asked.sealed)
        return if (asked is PhoneFor.None) new(id, mayMakeKey, keep) else asked
    }

    /** A phone by a new key, once [keep] has its encrypted form on the disk. */
    private suspend fun new(
        id: HostId,
        mayMakeKey: Boolean,
        keep: (ByteArray) -> Boolean,
    ): PhoneFor =
        when (val new = rust.newKey()) {
            is KeyRead.Key -> {
                val secret = new.key.bytes()
                val sealed = sealed(secret, id, mayMakeKey)
                secret.fill(0)
                when (sealed) {
                    is Sealed.With -> {
                        if (keep(sealed.bytes)) make(id, sealed.bytes, new.key) else PhoneFor.None
                    }

                    is Sealed.KeyNotFound -> {
                        PhoneFor.KeyNotFound
                    }

                    is Sealed.Not -> {
                        PhoneFor.None
                    }
                }
            }

            is KeyRead.NotOne -> {
                PhoneFor.None
            }

            is Broke -> {
                PhoneFor.Bug(new)
            }
        }

    private fun sealed(
        secret: ByteArray,
        id: HostId,
        mayMakeKey: Boolean,
    ): Sealed =
        if (mayMakeKey) {
            safe.seal(secret, id.bytes())?.let(Sealed::With) ?: Sealed.Not
        } else {
            safe.sealWithKept(secret, id.bytes())
        }

    /** Whether [phone] is the host's still, and no other has taken its place. */
    fun isOf(
        id: HostId,
        phone: Phone,
    ): Boolean = made[id]?.phone === phone

    /**
     * Gives back what the phone of the host [id] uses, until it pairs or keeps a link again. If there
     * is no key of it in the host's [entry] any more, or no entry, the phone goes with its key.
     */
    suspend fun rest(
        id: HostId,
        entry: Entry?,
    ) {
        val key = entry?.key ?: entry?.askedKey
        if (key == null) letGo(id) else made[id]?.phone?.close()
    }

    private suspend fun letGo(id: HostId) {
        made.remove(id)?.phone?.close()
    }

    private suspend fun make(
        id: HostId,
        sealed: ByteArray,
        key: PhoneKey,
    ): PhoneFor.One {
        letGo(id)
        return PhoneFor.One(rust.phone(key, appVersion), sealed).also { made[id] = it }
    }
}

/** What came of looking for a host's phone. */
internal sealed interface PhoneFor {
    class One(
        val phone: Phone,
        /** Its key, encrypted: what a host's file has. */
        val sealed: ByteArray,
    ) : PhoneFor

    /** There is no key, it cannot be read, or a new one could not be kept. */
    data object None : PhoneFor

    /**
     * There is none to pair with, since the key in the Keystore was not found and none may be made. Only
     * [Phones.toPair] says so.
     */
    data object KeyNotFound : PhoneFor

    class Bug(
        val broke: Broke,
    ) : PhoneFor
}
