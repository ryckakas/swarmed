package dev.kauneckas.swarmed.share

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.GeneralSecurityException
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** What came of reading one image. */
internal enum class Took {
    Whole,

    /** It has more bytes than there was room for. */
    TooLarge,

    /** The other app gave nothing, or stopped in the middle, or took too long. */
    Unread,

    /** The phone could not write it, as when it is full. */
    NotKept,
}

/**
 * One image of a share on the disk, as the other app gave it and encrypted with the share's own [key].
 *
 * It is in pieces of 1 MB, so that no more than one lies in memory twice. Each is bound to the [number] of
 * the image, to its place in that and to whether it is the last. So none can take the place of another, and
 * a file that was cut short is noticed.
 */
internal class SealedImage(
    private val file: File,
    key: ByteArray,
    private val number: Int,
) {
    private val key = SecretKeySpec(key, "AES")

    /** About how many bytes it has, once it is written. */
    val size: Long get() = file.length()

    private class NotWritten(
        why: IOException,
    ) : IOException(why)

    /**
     * Writes all that [from] has, if that is no more than [most] bytes, and as long as it [isWanted].
     * Whatever else [from] throws than an [IOException] is for the caller.
     */
    fun write(
        from: InputStream,
        most: Long,
        isWanted: () -> Boolean,
    ): Took =
        try {
            notWritten { FileOutputStream(file) }.use { to ->
                pieces(from, most, isWanted, to).also { notWritten { to.fd.sync() } }
            }
        } catch (_: NotWritten) {
            Took.NotKept
        } catch (_: IOException) {
            Took.Unread
        }

    /** One byte more is read than a piece has: only by that it is known which one is the last. */
    private fun pieces(
        from: InputStream,
        most: Long,
        isWanted: () -> Boolean,
        to: OutputStream,
    ): Took {
        val piece = ByteArray(PIECE + 1)
        var place = 0
        var held = 0
        var whole = 0L
        do {
            held = from.fills(piece, held, isWanted)
            val size = held.coerceAtMost(PIECE)
            val isLast = held == size
            whole += size
            if (whole > most) return Took.TooLarge
            val sealed = sealed(piece, size, Bound(place++, isLast))
            notWritten { to.write(sealed) }
            piece[0] = piece[PIECE]
            held -= size
        } while (!isLast)
        return if (whole == 0L) Took.Unread else Took.Whole
    }

    /** How much there is in [piece] now, if it is still wanted. */
    private fun InputStream.fills(
        piece: ByteArray,
        held: Int,
        isWanted: () -> Boolean,
    ): Int {
        var there = held
        while (there < piece.size) {
            val came = read(piece, there, piece.size - there)
            if (!isWanted()) throw IOException("nobody wants it any more")
            if (came < 0) break
            there += came
        }
        return there
    }

    /** All of it as it came, or null if it is not whole any more. */
    fun read(): ByteArray? {
        val length = file.length()
        // The last piece has to have something in it, or the file ends within what is around one.
        if ((length - 1) % SEALED < AROUND) return null
        return try {
            opened((length + SEALED - 1) / SEALED, length)
        } catch (_: IOException) {
            null
        } catch (_: GeneralSecurityException) {
            null
        }
    }

    private fun opened(
        pieces: Long,
        length: Long,
    ): ByteArray {
        val whole = ByteArray((length - pieces * AROUND).toInt())
        val sealed = ByteArray(SEALED)
        file.inputStream().use { from ->
            for (place in 0 until pieces.toInt()) {
                val size = from.fills(sealed, held = 0) { true }
                val piece = opened(sealed, size, Bound(place, isLast = place + 1L == pieces))
                piece.copyInto(whole, place * PIECE)
            }
        }
        return whole
    }

    fun delete() {
        file.delete()
    }

    private inner class Bound(
        private val place: Int,
        private val isLast: Boolean,
    ) {
        fun bytes(): ByteArray = "image $number, piece $place, last $isLast".toByteArray()
    }

    private fun sealed(
        piece: ByteArray,
        size: Int,
        boundTo: Bound,
    ): ByteArray {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD(boundTo.bytes())
        return cipher.iv + cipher.doFinal(piece, 0, size)
    }

    private fun opened(
        sealed: ByteArray,
        size: Int,
        boundTo: Bound,
    ): ByteArray {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG * Byte.SIZE_BITS, sealed, 0, IV))
        cipher.updateAAD(boundTo.bytes())
        return cipher.doFinal(sealed, IV, size - IV)
    }

    private inline fun <T> notWritten(does: () -> T): T =
        try {
            does()
        } catch (why: IOException) {
            throw NotWritten(why)
        }

    companion object {
        private const val CIPHER = "AES/GCM/NoPadding"
        private const val KEY = 32
        private const val IV = 12
        private const val TAG = 16
        private const val PIECE = 1024 * 1024
        private const val AROUND = IV + TAG
        private const val SEALED = PIECE + AROUND

        /** A key for one share, which nothing else is ever encrypted with. */
        fun newKey(): ByteArray = ByteArray(KEY).also(SecureRandom()::nextBytes)
    }
}
