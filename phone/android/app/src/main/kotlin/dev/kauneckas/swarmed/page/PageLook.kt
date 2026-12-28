package dev.kauneckas.swarmed.page

/**
 * The user's look, as a host's page gave it to the app for the next page of the same host: that is
 * drawn in it at once, before it has heard anything of the host.
 *
 * [text] is the page's own, and is never read here. It has the user's own stylesheet in it, so nothing
 * of a look is ever in a log or in the text of an exception. That is why this is no data class, which
 * would say all of it as a string.
 */
internal class PageLook private constructor(
    val text: String,
    /** The colour behind the page, as `#rrggbb`, or null if that is none. */
    val background: String?,
) {
    fun isSameAs(other: PageLook?): Boolean = text == other?.text && background == other.background

    companion object {
        /** The most that a look has as text, in UTF-16 units. */
        const val LONGEST = 262_144

        private val COLOUR = Regex("#[0-9a-fA-F]{6}")

        /** Null without a [text], or if that is too long. A [background] that is none is left out. */
        fun of(
            text: String?,
            background: String?,
        ): PageLook? =
            text
                ?.takeIf { it.length <= LONGEST }
                ?.let { PageLook(it, background?.takeIf(COLOUR::matches)) }
    }
}
