package dev.kauneckas.swarmed.share

import android.graphics.Bitmap
import android.graphics.BlendMode
import android.graphics.Color
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.graphics.PixelFormat
import android.util.Size
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.sqrt

/** An image of a share, which nothing has looked into yet. */
internal fun interface SharedImage {
    /** Draws it anew. It may take seconds, and is for any thread but the main one. */
    fun drawn(): Drawn
}

/** What came of drawing an image. */
internal sealed interface Drawn {
    /** It is a JPEG of the app's own now, with nothing of the file that another app gave. */
    class Anew(
        val jpeg: ByteArray,
    ) : Drawn

    /** It is no image that this phone can read, or it is past a limit, or not whole any more. */
    data object Unread : Drawn
}

/**
 * Draws the images of shares anew, for the page that puts them somewhere.
 *
 * - **Android's decoder runs in the app's own process,** which holds the way to the user's hosts, and any app
 *   can share a file that was made to break it. So nothing calls this before the user has proved that it is
 *   them, seen that something was shared and chosen where it goes. Until then such a file is only read,
 *   counted and encrypted ([ImageReads]).
 * - **One at a time in the whole app,** as each takes much memory: the file, what is drawn, and its JPEG.
 * - **Nothing of what is drawn is kept** on the phone's disk.
 */
internal class ImageDraws(
    private val draw: (ByteArray) -> Drawn = ::drawnAnew,
) {
    @Synchronized
    fun draws(image: SealedImage): Drawn =
        try {
            image.read()?.let(draw) ?: Drawn.Unread
        } catch (_: OutOfMemoryError) {
            // The next one may be smaller, and what this one took is free again.
            Drawn.Unread
        }
}

/**
 * The image in these [bytes], as large as the page would make it of a photo that the user adds there. So
 * where it was taken, by what and when is in it no more, and neither is anything else that lay in the file.
 */
internal fun drawnAnew(bytes: ByteArray): Drawn =
    try {
        val source = ImageDecoder.createSource(ByteBuffer.wrap(bytes))
        val bitmap =
            ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                // Known from its first bytes, before there is room for a single pixel of it.
                if (!isDrawable(info.size, info.mimeType)) throw PastTheLimits()
                val size = sizeFor(info.size)
                decoder.setTargetSize(size.width, size.height)
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
                // A JPEG has nothing that lets something through, and would show black there.
                decoder.setPostProcessor { canvas ->
                    canvas.drawColor(Color.WHITE, BlendMode.DST_OVER)
                    PixelFormat.OPAQUE
                }
            }
        jpegOf(bitmap)
    } catch (_: IOException) {
        Drawn.Unread
    } catch (expected: RuntimeException) {
        // Whatever Android's decoder makes of a file that another app wrote.
        Drawn.Unread
    }

private class PastTheLimits : RuntimeException()

private fun jpegOf(bitmap: Bitmap): Drawn =
    try {
        val jpeg = ByteArrayOutputStream()
        val isWhole = bitmap.compress(Bitmap.CompressFormat.JPEG, QUALITY, jpeg)
        if (isWhole) Drawn.Anew(jpeg.toByteArray()) else Drawn.Unread
    } finally {
        bitmap.recycle()
    }

/** A JPEG can be read at a fraction of its size, and the largest cameras make them. Others cannot. */
internal fun isDrawable(
    size: Size,
    kind: String,
): Boolean {
    val most = if (kind == "image/jpeg") MOST_OF_A_JPEG else MOST_OF_ANOTHER
    return maxOf(size.width, size.height) <= LONGEST_SIDE && size.pixels <= most
}

/** As [size], or as much smaller as it takes to be within what the page has of a photo. */
internal fun sizeFor(size: Size): Size {
    val byPixels = sqrt(MOST_DRAWN.toDouble() / size.pixels)
    val bySide = LONGEST_DRAWN.toDouble() / maxOf(size.width, size.height)
    val scale = minOf(1.0, byPixels, bySide)
    return Size(size.width.scaled(scale), size.height.scaled(scale))
}

private val Size.pixels: Long get() = width.toLong() * height

private fun Int.scaled(by: Double): Int = (this * by).toInt().coerceAtLeast(1)

private const val LONGEST_SIDE = 32_000
private const val MOST_OF_A_JPEG = 210_000_000L
private const val MOST_OF_ANOTHER = 64_000_000L

/** The first step that `ui/src/phone/photos.ts` tries for a photo, so that the page need not do it again. */
private const val MOST_DRAWN = 5_000_000L
private const val LONGEST_DRAWN = 8_000
private const val QUALITY = 85
