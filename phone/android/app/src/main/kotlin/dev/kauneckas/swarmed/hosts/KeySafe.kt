package dev.kauneckas.swarmed.hosts

/**
 * Encrypts the keys that hosts know the phone by. [AndroidKeySafe] is the one the app uses. It is an
 * interface since there is no Keystore where the tests without a device run.
 */
interface KeySafe {
    /** [secret] encrypted, to be opened for [host] alone. Null if the phone cannot do that now. */
    fun seal(
        secret: ByteArray,
        host: HostId,
    ): ByteArray?

    /** What was given to [seal], or null if it cannot be read, be it for now or for good. */
    fun open(
        sealed: ByteArray,
        host: HostId,
    ): ByteArray?
}
