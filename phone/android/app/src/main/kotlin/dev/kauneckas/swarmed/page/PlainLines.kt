package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.cutTo
import dev.kauneckas.swarmed.hosts.inOneLine

/**
 * What a page [said] for a screen of the app's own, as at most [MOST_LINES] entries that can be shown
 * there, each of at most [LINE_LENGTH] letters and in one line.
 *
 * **An entry is words and nothing else** ([isWords]). One that has any other sign is left out whole, so
 * that no address and no markup gets there. It is never mended: what is left of an address without its
 * signs may still be read as one. Every place that shows such an entry goes by this one rule.
 */
internal fun plainLines(said: String): List<String> {
    // Cut first, so that it takes no time to look through whatever a page says.
    val lines = said.take(MOST_READ).lines()
    // How the last one goes on is not known then, nor whether it is words.
    val whole = if (said.length > MOST_READ) lines.dropLast(1) else lines
    return whole
        .asSequence()
        .map(::inOneLine)
        .filter(::isWords)
        .map { it.cutTo(LINE_LENGTH) }
        .take(MOST_LINES)
        .toList()
}

internal const val MOST_LINES = 4
internal const val LINE_LENGTH = 48
private const val MOST_READ = 2_000
