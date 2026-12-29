package dev.kauneckas.swarmed.page

/**
 * What the user typed at one [place] of a host's page and has not sent. The page names the place, and
 * [text] is the page's own: the app compares the one and reads neither.
 *
 * Neither is ever in a log or in the text of an exception, nor how long they are. That is why this is
 * no data class, which would say all of it as a string.
 */
internal class Draft(
    val place: String,
    val text: String,
    /** When a page last changed it, in milliseconds since 1970. */
    val changedAt: Long,
    /**
     * The same for as long as there is something at the place, however it changes. So a text that was
     * sent is told from the next one there.
     */
    val since: Any = Any(),
) {
    fun changed(
        text: String,
        at: Long,
    ) = Draft(place, text, at, since)

    /** One that was changed later than [now] is of a clock that was wrong then. */
    fun notAfter(now: Long) = if (changedAt > now) changed(text, now) else this

    companion object {
        /** The longest name of a place, in UTF-16 units. */
        private const val LONGEST_PLACE = 1_024

        /** The longest text, in the same. */
        private const val LONGEST = 262_144

        /** How long all texts of one host are together at most. */
        private const val LONGEST_IN_ALL = 1_048_576

        /** How many places of one host have a text at once. */
        private const val MOST = 200

        /** Whether [text] may be kept at this [place] beside what the [others] have. */
        fun fits(
            place: String,
            text: String,
            others: List<Draft>,
        ): Boolean {
            val length = others.sumOf { it.text.length } + text.length
            val isShort = place.length <= LONGEST_PLACE && text.length <= LONGEST
            return isShort && length <= LONGEST_IN_ALL && others.size < MOST
        }
    }
}
