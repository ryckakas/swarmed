package dev.kauneckas.swarmed.page

import java.security.MessageDigest

/** Which version of a UI it is: a SHA-256 over all of its files, as the host's build made it. */
@JvmInline
internal value class Fingerprint private constructor(
    val hex: String,
) {
    companion object {
        /** The fingerprint that [text] is, or null if it is none: it comes from a host. */
        fun read(text: String?): Fingerprint? =
            text?.takeIf { it.isSha256() }?.let { Fingerprint(it) }
    }
}

/** Whether it is a SHA-256 as this package writes them, which is safe as the name of a file. */
internal fun String.isSha256(): Boolean =
    length == SHA256_DIGITS && all { it in '0'..'9' || it in 'a'..'f' }

internal fun sha256(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

internal const val SHA256_DIGITS = 64
