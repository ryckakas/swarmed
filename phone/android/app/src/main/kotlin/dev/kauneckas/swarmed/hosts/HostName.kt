package dev.kauneckas.swarmed.hosts

/** The longest name of a host, in characters: as in `crates/protocol/src/shown.rs`. */
const val HOST_NAME_LENGTH = 60

/**
 * What a host, or the user, [said] that it is called, as one line that can be shown: of at most
 * [HOST_NAME_LENGTH] characters, and without what shows nothing or changes how the text beside it is
 * read. It is empty when nothing is left.
 *
 * Rust has done the same to a name that a host sends. It is done here again because what is kept and
 * shown may not hang on that, and because the user can paste anything into a name.
 */
fun shownName(said: String): String {
    val seen = said.codePoints().filter { isBlank(it) || !isUnseen(it) }.toArray()
    val line = String(seen, 0, seen.size).split(blanks).filter(String::isNotEmpty).joinToString(" ")
    val end =
        line.offsetByCodePoints(
            0,
            minOf(HOST_NAME_LENGTH, line.codePointCount(0, line.length)),
        )
    return line.substring(0, end).trimEnd()
}

/** White space parts words, a line's end among it, which is a control character. */
private val blanks = Regex("""[\t-\r\u0085\p{Z}]+""")

private fun isBlank(letter: Int): Boolean = blanks.matches(String(Character.toChars(letter)))

private fun isUnseen(letter: Int): Boolean =
    when (Character.getType(letter).toByte()) {
        // Direction marks and what joins letters are among the second.
        Character.CONTROL, Character.FORMAT -> true

        // Half a letter, or none that everybody has.
        Character.SURROGATE, Character.PRIVATE_USE, Character.UNASSIGNED -> true

        else -> unseenLetters.any { letter in it }
    }

/** Letters and marks, by their kind, that draw nothing all the same. */
private val unseenLetters =
    listOf(
        0x34f..0x34f,
        0x115f..0x1160,
        0x17b4..0x17b5,
        0x180b..0x180f,
        0x2800..0x2800,
        0x3164..0x3164,
        0xfe00..0xfe0f,
        0xffa0..0xffa0,
        0xe0100..0xe01ef,
    )
