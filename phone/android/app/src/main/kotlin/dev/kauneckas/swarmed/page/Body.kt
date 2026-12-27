package dev.kauneckas.swarmed.page

import java.io.ByteArrayOutputStream

/** The body of an ask, as its pieces come. It holds a [share] of the room for what has come. */
internal class Body(
    /** How many pieces the page said there are. */
    private val pieces: Long,
    private val share: Room.Share,
) {
    private val bytes = ByteArrayOutputStream()
    private var came = 0L

    val isWhole: Boolean get() = came == pieces

    /** Takes one more piece, and says how it stands then. */
    fun takes(piece: PageSays.Piece): Now {
        val more = piece.text.toByteArray()
        came++
        return when {
            piece.last != isWhole -> {
                Now.Broken
            }

            bytes.size() + more.size > LARGEST || !share.holds(more.size) -> {
                Now.TooLarge
            }

            else -> {
                bytes.write(more, 0, more.size)
                if (isWhole) Now.Whole else Now.Coming
            }
        }
    }

    /** All of it, once: it is not kept here any longer than it takes to send it. */
    fun taken(): ByteArray = bytes.toByteArray().also { bytes.reset() }

    enum class Now {
        Coming,
        Whole,

        /** The last piece is another than the page said. */
        Broken,

        /** The body, or all of them together, is more than the app takes. */
        TooLarge,
    }

    companion object {
        /** As much as a host takes: `MAX_BODY_BYTES` in `crates/serve/src/server.rs`. */
        const val LARGEST = 8 * 1024 * 1024
    }
}
