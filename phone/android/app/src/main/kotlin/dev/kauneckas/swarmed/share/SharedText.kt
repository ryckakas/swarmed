package dev.kauneckas.swarmed.share

/** The most characters that a shared text may have, once what nobody sees is dropped. */
internal const val LONGEST_TEXT = 20_000

/**
 * What is left of a [text] that another app shared, or null if it is longer than [LONGEST_TEXT]: it is
 * refused then and not cut, since nobody could tell what is missing.
 *
 * **What a reader cannot see is dropped,** as it could be meant for the agent alone: control characters,
 * those that turn the direction in which text is drawn, and those that are drawn as nothing. Each line end
 * becomes `\n`, and tabs stay.
 *
 * It is what the core does with the text of a `swarmed://` link (`crates/core/src/links.rs`), and
 * `crates/protocol/cases/shared-text.json` holds both to the same.
 */
internal fun plainText(text: String): String? {
    val seen = StringBuilder(text.length)
    var isAfterSelector = false
    text.replace("\r\n", "\n").codePoints().forEach { character ->
        val isSelector = character in SELECTORS
        when {
            character in LINE_ENDS -> seen.append('\n')

            // Of a run of them the first says how the character before it is drawn, such as an emoji. The
            // rest could carry anything.
            NOT_SEEN.any { character in it } || (isSelector && isAfterSelector) -> return@forEach

            else -> seen.appendCodePoint(character)
        }
        isAfterSelector = isSelector
    }
    return seen.toString().takeIf { it.codePointCount(0, it.length) <= LONGEST_TEXT }
}

/** The characters from one to another, by their numbers as Unicode writes them, or one alone. */
private fun characters(written: String): IntRange {
    val (first, last) = written.split('-').let { it.first() to it.last() }
    return first.toInt(radix = 16)..last.toInt(radix = 16)
}

private val SELECTORS = characters("FE00-FE0F")
private val LINE_ENDS = setOf('\n'.code, '\r'.code, '\u2028'.code, '\u2029'.code)
private val NOT_SEEN =
    listOf(
        // Control characters but the tab and what ends a line.
        "0000-0008",
        "000B-000C",
        "000E-001F",
        "007F-009F",
        "00AD",
        "061C",
        "180E",
        "200B-200F",
        "202A-202E",
        "2060-2064",
        "2066-206F",
        // Half of a character, which the core's text cannot have.
        "D800-DFFF",
        "FEFF",
        "FFF9-FFFB",
        "13430-1343F",
        "1D173-1D17A",
        // Tags, which can spell out a whole sentence.
        "E0000-E007F",
        "E0100-E01EF",
    ).map(::characters)
