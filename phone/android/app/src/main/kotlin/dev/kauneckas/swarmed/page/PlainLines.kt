package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.shownName

/**
 * What a page [said] for a screen of the app's own, as at most [MOST_LINES] lines that can be shown:
 * each of at most [LINE_LENGTH] letters, and without what shows nothing or changes how the text beside
 * it is read. An address in it is words like any other: nothing may make a link of it.
 */
internal fun plainLines(said: String): List<String> =
    // Cut first, so that it takes no time to look through whatever a page says.
    said
        .take(MOST_LINES * LINE_LENGTH * 2)
        .lineSequence()
        .map(::plainLine)
        .filter(String::isNotEmpty)
        .take(MOST_LINES)
        .toList()

/** Word by word, by the rule for a host's name, which is as strict and too short for a line. */
private fun plainLine(said: String): String {
    val words = said.split(' ').map(::shownName).filter(String::isNotEmpty)
    val line = words.joinToString(" ")
    val letters = line.codePointCount(0, line.length)
    return line.substring(0, line.offsetByCodePoints(0, minOf(LINE_LENGTH, letters))).trimEnd()
}

internal const val MOST_LINES = 8
internal const val LINE_LENGTH = 100
