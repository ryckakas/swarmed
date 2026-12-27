package dev.kauneckas.swarmed.page

/** Text that gathers until it goes to the page, as much as fits in one piece. */
internal class Packed {
    private val text = StringBuilder()

    val isEmpty: Boolean get() = text.isEmpty()
    val isFull: Boolean get() = text.length == PIECE

    /** Takes as much of [more] as there is room for, [from] there on, and says where the rest begins. */
    fun takes(
        more: String,
        from: Int,
    ): Int {
        val to = more.betweenLetters(from, from + PIECE - text.length)
        text.append(more, from, to)
        return to
    }

    /** All that has gathered, which begins anew. */
    fun taken(): String = text.toString().also { text.setLength(0) }
}
