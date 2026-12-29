package dev.kauneckas.swarmed.page

import java.lang.Character.UnicodeScript

/**
 * Whether this is words: letters and digits of any script with the marks that belong to them, spaces, and
 * the few signs that a short name of a thing needs ([SIGNS]).
 *
 * So there is no dot, slash or colon in it, and no address. What only looks like one is no letter here
 * either:
 *
 * - **Letters that look like a dot, a slash or a colon,** among them the tones of Lisu, whose other letters
 *   look like capitals of ours. So most of what is written in Lisu is left out.
 * - **A zero that looks like a dot,** which the Arabic digits have, but within a number.
 * - **Letters of two scripts in one word,** of which one may look like a sign beside the other. Those that
 *   Chinese, Japanese and Korean are written with do stand beside each other and beside Latin ones.
 *
 * A mark belongs to a letter of its own script or is made for any, and few of them stand on one letter. A
 * pile of them would cover what is above it.
 */
internal fun isWords(line: String): Boolean {
    val words = Words()
    return line.codePoints().toArray().all(words::take) && words.hasLetter
}

internal const val SIGNS = " '’,-()&"

/** What was read of a line so far. */
private class Words {
    var hasLetter = false
        private set

    /** The script of the word that it is in, once a letter has said it. */
    private var script: UnicodeScript? = null

    /** The letter or the digit that it is at with its marks, or null after a sign. */
    private var at: Int? = null
    private var marks = 0

    /** Reads the next one, and says whether the line may have it there. */
    fun take(next: Int): Boolean =
        when (Character.getType(next).toByte()) {
            Character.UPPERCASE_LETTER,
            Character.LOWERCASE_LETTER,
            Character.TITLECASE_LETTER,
            Character.MODIFIER_LETTER,
            Character.OTHER_LETTER,
            -> isLetter(next).also { begins(next) }

            Character.DECIMAL_DIGIT_NUMBER -> isDigit(next).also { begins(next) }

            Character.NON_SPACING_MARK, Character.COMBINING_SPACING_MARK -> isMark(next)

            else -> isSign(next)
        }

    private fun begins(next: Int) {
        at = next
        marks = 0
    }

    private fun isLetter(next: Int): Boolean {
        hasLetter = true
        val its = UnicodeScript.of(next)
        if (its == UnicodeScript.COMMON) return next in ofEveryScript
        val before = script ?: its
        script = its
        val isOneWord = before == its || besideEachOther.containsAll(setOf(before, its))
        return isOneWord && lookLikeSigns.none { next in it }
    }

    private fun isDigit(next: Int): Boolean {
        val number = arabicDigits.find { next == it.first } ?: return true
        return at?.let { it in number } == true
    }

    private fun isMark(next: Int): Boolean {
        val letter = at ?: return false
        marks++
        val its = UnicodeScript.of(next)
        val belongs =
            if (its == UnicodeScript.INHERITED) {
                marks <= MOST_OF_ANY
            } else {
                its == UnicodeScript.of(letter) && marks <= MOST_OF_ITS_OWN
            }
        return belongs && lookLikeSigns.none { next in it }
    }

    private fun isSign(next: Int): Boolean {
        script = null
        at = null
        return Character.isBmpCodePoint(next) && next.toChar() in SIGNS
    }

    private companion object {
        /** Three is what old Greek has. */
        const val MOST_OF_ANY = 3

        /** Burmese has as many, mostly beside and below its letter. */
        const val MOST_OF_ITS_OWN = 6
    }
}

private val besideEachOther =
    setOf(
        UnicodeScript.LATIN,
        UnicodeScript.HAN,
        UnicodeScript.HIRAGANA,
        UnicodeScript.KATAKANA,
        UnicodeScript.HANGUL,
        UnicodeScript.BOPOMOFO,
    )

/** Letters that Unicode counts to no script: two that look like an apostrophe, and Japan's long vowel. */
private val ofEveryScript = setOf(0x2bb, 0x2bc, 0x30fc, 0xff70)

/** From the zero, which looks like a dot, to the nine. */
private val arabicDigits = listOf(0x660..0x669, 0x6f0..0x6f9)

/** By Unicode's own list of what is taken for something else, `confusables.txt`. */
private val lookLikeSigns =
    listOf(
        // Latin: an l with a dot behind it, clicks like strokes, and a dot that is a letter.
        0x13f..0x140,
        0x1c0..0x1c3,
        0xa78f..0xa78f,
        // The tones of Lisu.
        0xa4f8..0xa4fd,
        // A dot among the letters of Korea, and those that are put together to one.
        0x318d..0x318d,
        0x119e..0x119e,
        0x11a2..0x11a2,
        // The strokes of Chinese that stand alone.
        0x4e36..0x4e36,
        0x4e3f..0x4e3f,
        // Tone marks of China and Korea at the corners of a letter, for any script.
        0x302a..0x302f,
        // Coptic, and Canada's syllables.
        0x2cc6..0x2cc7,
        0x1427..0x1427,
    )
