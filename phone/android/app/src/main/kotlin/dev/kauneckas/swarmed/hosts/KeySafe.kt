package dev.kauneckas.swarmed.hosts

/**
 * Encrypts what only this phone may read: the keys that hosts know it by, where their pushes go, and what
 * was typed for them and not sent. [AndroidKeySafe] is the one the app uses. It is an interface since
 * there is no Keystore where the tests without a device run.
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
     *
     * It makes a key where it finds none. If there was one all the same, the new one takes its place, and
     * nobody can read any more what the old one has encrypted. [sealWithKept] is for where that must not
     * happen.
     */
    fun seal(
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray?

    /**
     * The same, but it makes a key only where it is certain that there is none. It looks for the key and
     * encrypts in this one call: whoever looked first and called [seal] after that could have the key go
     * missing between the two.
     */
    fun sealWithKept(
        secret: ByteArray,
        boundTo: ByteArray,
    ): Sealed

    /**
     * What was given to [seal] or [sealWithKept], or null if it cannot be read, be it for now or for good.
     */
    fun open(
        sealed: ByteArray,
        boundTo: ByteArray,
    ): ByteArray?
}

/** What came of [KeySafe.sealWithKept]. */
sealed interface Sealed {
    class With(
        /** The secret encrypted, as [KeySafe.open] takes it. */
        val bytes: ByteArray,
    ) : Sealed

    /** No key was found, though there may be one, and none was made. */
    data object KeyNotFound : Sealed

    /** The phone cannot do it now for another reason, such as a key that is there and does not work. */
    data object Not : Sealed
}
