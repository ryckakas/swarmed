package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Side

/** How far a page and the app are with each other. */
sealed interface Talks {
    /** The page has not said hello yet. */
    data object NotYet : Talks

    data object Together : Talks

    /** They have no protocol number in common, so the page says nothing more. */
    data class Apart(
        /** The one to be updated: the app, or the host whose page it is. */
        val older: Side,
    ) : Talks
}

/** The protocol numbers that the app speaks: `SPOKEN` in `crates/protocol/src/numbers.rs`. */
internal val SPOKEN = listOf(1L)

/** The number to go by with a page that speaks [theirs]: the newest of both, or null for none. */
internal fun picked(theirs: List<Long>): Long? = SPOKEN.filter { it in theirs }.maxOrNull()

/** Which side is older when none is in common, by the newest number of each. */
internal fun older(theirs: List<Long>): Side =
    if (SPOKEN.max() < (theirs.maxOrNull() ?: 0L)) Side.App else Side.Host
