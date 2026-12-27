package dev.kauneckas.swarmed.page

/**
 * How much of an answer goes to the page in one message, in UTF-16 units at most. Small enough that
 * neither the page nor the app's own screen stands still for one.
 */
internal const val PIECE = 64 * 1024

/**
 * Calls [each] with this text, which is in UTF-8, in pieces of at most [most] units, 4 or more, and
 * says of each whether it is the last. There is one at least. None ends inside a letter.
 *
 * Each is made from its own bytes, so that megabytes are never one string. It has as many bytes as it
 * may have units, since no letter has more units than bytes. Android's decoder could fill a piece
 * better, but puts half a letter at its end where only one unit is left.
 */
internal inline fun ByteArray.inPieces(
    most: Int = PIECE,
    each: (String, Boolean) -> Unit,
) {
    var from = 0
    do {
        val to = betweenLetters(from + most)
        each(String(this, from, to - from, Charsets.UTF_8), to == size)
        from = to
    } while (from < size)
}

/** The same for a text that is one string already, as a line of the events is. */
internal inline fun String.inPieces(
    most: Int = PIECE,
    each: (String, Boolean) -> Unit,
) {
    var from = 0
    do {
        val to = betweenLetters(from + most)
        each(substring(from, to), to == length)
        from = to
    } while (from < length)
}

/** [at], or the place up to three before it where a letter begins. */
internal fun ByteArray.betweenLetters(at: Int): Int {
    if (at >= size) return size
    val begins =
        (at downTo at - LONGEST_REST).find {
            this[it].toInt() and REST != REST_OF_A_LETTER
        }
    // Bytes that are no text begin a letter nowhere.
    return begins ?: at
}

internal fun String.betweenLetters(at: Int): Int =
    when {
        at >= length -> length
        this[at - 1].isHighSurrogate() && this[at].isLowSurrogate() -> at - 1
        else -> at
    }

/** How many bytes follow the first of a letter at most. Each begins with the bits 10. */
private const val LONGEST_REST = 3
private const val REST = 0b1100_0000
private const val REST_OF_A_LETTER = 0b1000_0000
