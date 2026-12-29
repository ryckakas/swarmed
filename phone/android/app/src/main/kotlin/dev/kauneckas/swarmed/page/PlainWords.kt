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
 * - **Digits that look like a dot.** The zero of Arabic does, so it stands within a number alone, and
 *   digits of Arabic are in no word of another script. No number has digits of two kinds.
 * - **Letters of two scripts in one word,** of which one may look like a sign beside the other. Those that
 *   Chinese, Japanese and Korean are written with do stand beside each other and beside Latin ones.
 *
 * A mark belongs to a letter of its own script, or is one of the few for any letter that words are written
 * with ([ofAnyLetter]). Others of those draw a stroke through a letter or a dot beside it. Few marks stand
 * on one letter, since a pile of them would cover what is above it.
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
        return goesOnIn(its) && lookLikeSigns.none { next in it }
    }

    /** Whether the word that it is in may go on with one of this script. */
    private fun goesOnIn(its: UnicodeScript): Boolean {
        val before = script ?: its
        script = its
        return before == its || besideEachOther.containsAll(setOf(before, its))
    }

    private fun isDigit(next: Int): Boolean {
        val zero = zeroOf(next)
        val before = at?.takeIf(Character::isDigit)
        val isOneNumber = before == null || zeroOf(before) == zero
        if (zero !in arabicZeros) return isOneNumber
        val isDot = next == zero && before == null
        return goesOnIn(UnicodeScript.ARABIC) && isOneNumber && !isDot
    }

    private fun isMark(next: Int): Boolean {
        val letter = at ?: return false
        marks++
        val its = UnicodeScript.of(next)
        val belongs =
            if (its == UnicodeScript.INHERITED) {
                marks <= MOST_OF_ANY && ofAnyLetter.any { next in it }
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

/** They look like a dot. The second is that of Persian and Urdu. */
private val arabicZeros = setOf(0x660, 0x6f0)

/** The zero of the ten digits that this one is of. */
private fun zeroOf(digit: Int): Int = digit - Character.getNumericValue(digit)

/**
 * The marks that Unicode counts to no script and that words need. It is a list of those that may stand, and
 * not of those that may not, since a phone's Android can know marks that nobody here has looked at.
 */
private val ofAnyLetter =
    listOf(
        // The accents, but for five strokes through a letter and a dot at its upper right.
        0x300..0x333,
        0x339..0x357,
        0x359..0x36f,
        // Arabic.
        0x64b..0x655,
        0x670..0x670,
        // Japan's voiced sounds.
        0x3099..0x309a,
    )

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
