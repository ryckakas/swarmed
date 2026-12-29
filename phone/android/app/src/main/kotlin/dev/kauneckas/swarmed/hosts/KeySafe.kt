package dev.kauneckas.swarmed.hosts

/**
 * Encrypts what only this phone may read: the keys that hosts know it by, and what was typed for them
 * and not sent. [AndroidKeySafe] is the one the app uses. It is an interface since there is no Keystore
 * where the tests without a device run.
 */
interface KeySafe {
    /**
     * How often it has made a key since the app started, or has tried to. What was encrypted before the
     * last time may not be readable any more.
     */
    val keysMade: Int

    /**
     * [secret] encrypted, to be opened with the same [boundTo] alone, which says what it is of. Null if
     * the phone cannot do that now.
     */
    fun seal(
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray?

    /** What was given to [seal], or null if it cannot be read, be it for now or for good. */
    fun open(
        sealed: ByteArray,
        boundTo: ByteArray,
    ): ByteArray?
}
