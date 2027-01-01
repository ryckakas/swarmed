package dev.kauneckas.swarmed.share

import android.graphics.Bitmap
import java.nio.ByteBuffer

/**
 * What a phone's camera makes of a picture: a JPEG that says of itself, by the Exif format, that it is to be
 * turned to the right, and where it was taken.
 *
 * It is written here byte by byte, since only a library of its own would do it otherwise.
 */
internal object Camera {
    /** The place, as it is in the file: 51 degrees and 30 minutes. */
    val PLACE: ByteArray =
        ByteBuffer
            .allocate(PLACE_SIZE)
            .run {
                for (number in listOf(51, 1, 30, 1, 0, 1)) putInt(number)
                array()
            }

    fun takes(picture: Bitmap): ByteArray {
        val plain = picture.asFile()
        // The first two bytes say that it is a JPEG. What it says of itself comes next.
        return plain.copyOf(START) + says() + plain.copyOfRange(START, plain.size)
    }

    private fun says(): ByteArray {
        val begins = "Exif".toByteArray() + ByteArray(2)
        val size = 2 + begins.size + PLACE_AT + PLACE_SIZE
        return ByteBuffer
            .allocate(2 + size)
            .run {
                putShort(0xFFE1.toShort()).putShort(size.toShort()).put(begins)
                // From here on each place in it is counted.
                put("MM".toByteArray()).putShort(42).putInt(FIRST_AT)
                putShort(2)
                entry(tag = 0x0112, kind = SHORT, count = 1, value = TURNED_RIGHT shl 16)
                entry(tag = 0x8825, kind = LONG, count = 1, value = SECOND_AT)
                putInt(0)
                putShort(2)
                entry(tag = 1, kind = LETTERS, count = 2, value = 'N'.code shl 24)
                entry(tag = 2, kind = FRACTION, count = 3, value = PLACE_AT)
                putInt(0)
                put(PLACE)
                array()
            }
    }

    private fun ByteBuffer.entry(
        tag: Int,
        kind: Short,
        count: Int,
        value: Int,
    ) {
        putShort(tag.toShort()).putShort(kind).putInt(count).putInt(value)
    }

    private const val START = 2
    private const val TURNED_RIGHT = 6

    private const val LETTERS: Short = 2
    private const val SHORT: Short = 3
    private const val LONG: Short = 4
    private const val FRACTION: Short = 5

    /** Two lists of two entries each, and then the place. */
    private const val LIST_SIZE = 2 + 2 * 12 + 4
    private const val FIRST_AT = 8
    private const val SECOND_AT = FIRST_AT + LIST_SIZE
    private const val PLACE_AT = SECOND_AT + LIST_SIZE
    private const val PLACE_SIZE = 24
}
