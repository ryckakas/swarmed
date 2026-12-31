package dev.kauneckas.swarmed.share

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.util.Size
import androidx.core.graphics.createBitmap
import androidx.core.graphics.get
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Base64
import kotlin.math.abs

/** What becomes of an image of another app's before a page gets it. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ImageDrawsTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private fun bytes(
        width: Int,
        height: Int,
        colour: Int,
        format: Bitmap.CompressFormat = Bitmap.CompressFormat.PNG,
    ): ByteArray {
        val bitmap = createBitmap(width, height).apply { eraseColor(colour) }
        return ByteArrayOutputStream().also { bitmap.compress(format, 90, it) }.toByteArray()
    }

    private fun anew(bytes: ByteArray): ByteArray = (drawnAnew(bytes) as Drawn.Anew).jpeg

    private fun assertIsJpeg(bytes: ByteArray) =
        assertEquals(listOf(0xFF, 0xD8, 0xFF), bytes.take(3).map { it.toInt() and 0xFF })

    private fun assertColour(
        colour: Int,
        jpeg: ByteArray,
    ) {
        val seen = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size)[1, 1]
        val parts = listOf<(Int) -> Int>(Color::red, Color::green, Color::blue)
        val isIt = parts.all { abs(it(colour) - it(seen)) < 8 }
        assertTrue("${Integer.toHexString(colour)}, not ${Integer.toHexString(seen)}", isIt)
    }

    @Test
    fun `it is a JPEG of the app's own, whatever kind it was`() {
        for (kind in listOf(Bitmap.CompressFormat.PNG, Bitmap.CompressFormat.JPEG)) {
            val jpeg = anew(bytes(40, 30, Color.rgb(10, 120, 200), kind))
            assertIsJpeg(jpeg)
            assertColour(Color.rgb(10, 120, 200), jpeg)
        }
        assertIsJpeg(anew(Base64.getDecoder().decode(WEBP)))
    }

    @Test
    fun `what lies behind the picture, or beside it, is not in what is drawn`() {
        val secret = "taken at home".toByteArray()
        val jpeg = bytes(40, 30, Color.RED, Bitmap.CompressFormat.JPEG)
        // A comment right after the first two bytes, and more after the end.
        val length = secret.size + 2
        val comment = byteArrayOf(0xFF.toByte(), 0xFE.toByte(), 0, length.toByte()) + secret
        val given = jpeg.take(2).toByteArray() + comment + jpeg.drop(2) + secret
        val drawn = anew(given)
        assertTrue("taken at home" in String(given, Charsets.ISO_8859_1))
        assertFalse("taken at home" in String(drawn, Charsets.ISO_8859_1))
        assertColour(Color.RED, drawn)
    }

    @Test
    fun `where it lets something through it is white`() {
        assertColour(Color.WHITE, anew(bytes(20, 20, Color.TRANSPARENT)))
    }

    @Test
    fun `what is no image, or not all of one, is unread`() {
        val whole = bytes(300, 300, Color.GREEN, Bitmap.CompressFormat.JPEG)
        val none =
            listOf(
                ByteArray(0),
                "<svg xmlns='http://www.w3.org/2000/svg'/>".toByteArray(),
                "Water the roses".toByteArray(),
                ByteArray(5_000) { 0xFF.toByte() },
                whole.copyOf(20),
            )
        for (bytes in none) assertEquals("${bytes.size}", Drawn.Unread, drawnAnew(bytes))
    }

    @Test
    fun `what is past a limit is not drawn`() {
        val jpeg = "image/jpeg"
        assertTrue(isDrawable(Size(14_000, 15_000), jpeg))
        assertFalse(isDrawable(Size(14_001, 15_000), jpeg))
        assertTrue(isDrawable(Size(8_000, 8_000), "image/png"))
        assertFalse(isDrawable(Size(8_001, 8_000), "image/png"))
        assertFalse(isDrawable(Size(14_000, 15_000), "image/heif"))
        for (kind in listOf(jpeg, "image/png")) {
            assertTrue(isDrawable(Size(32_000, 1), kind))
            assertFalse(isDrawable(Size(32_001, 1), kind))
            assertFalse(isDrawable(Size(1, 32_001), kind))
            assertFalse(isDrawable(Size(Int.MAX_VALUE, Int.MAX_VALUE), kind))
        }
    }

    /** By a header alone that says so: no room is ever made for its pixels. */
    @Test
    fun `an image that says that it is huge is unread at once`() {
        val png = bytes(1, 1, Color.RED)
        // Its width and height, which follow the 16 bytes that each PNG begins with.
        val sides = byteArrayOf(0, 0, 0x7F, 0xFF.toByte(), 0, 0, 0x7F, 0xFF.toByte())
        sides.copyInto(png, 16)
        val sum =
            java.util.zip
                .CRC32()
                .apply { update(png, 12, 17) }
                .value
        for (at in 0..3) png[29 + at] = (sum shr (24 - 8 * at)).toByte()
        assertEquals(Drawn.Unread, drawnAnew(png))
    }

    @Test
    fun `it is made as large as the page has a photo at most, and never larger than it was`() {
        fun made(
            width: Int,
            height: Int,
        ) = sizeFor(Size(width, height)).let { it.width to it.height }
        assertEquals(40 to 30, made(40, 30))
        assertEquals(1 to 1, made(1, 1))
        assertEquals(8_000 to 1, made(32_000, 1))
        assertEquals(8_000 to 25, made(32_000, 100))
        val (width, height) = made(8_000, 6_000)
        assertTrue("$width x $height", width.toLong() * height in 4_990_000L..5_000_000L)
        assertEquals(4.0 / 3, width.toDouble() / height, 0.001)
        val drawn = anew(bytes(4_000, 2_000, Color.BLUE, Bitmap.CompressFormat.JPEG))
        val seen = BitmapFactory.decodeByteArray(drawn, 0, drawn.size)
        assertEquals(sizeFor(Size(4_000, 2_000)), Size(seen.width, seen.height))
    }

    @Test
    fun `one that is not whole on the disk is unread, and nothing looks into it`() {
        var looks = 0
        val draws =
            ImageDraws {
                looks++
                Drawn.Anew(it)
            }
        val key = SealedImage.newKey()
        val file = File(temporary.root, "1")
        val image = SealedImage(file, key, 1)
        assertEquals(Drawn.Unread, draws.draws(image))
        image.write("a picture".toByteArray().inputStream(), most = 100) { true }
        assertEquals("a picture", String((draws.draws(image) as Drawn.Anew).jpeg))
        file.writeBytes(file.readBytes().dropLast(1).toByteArray())
        assertEquals(Drawn.Unread, draws.draws(image))
        assertEquals(1, looks)
    }

    @Test
    fun `what takes more memory than there is is unread, and the next is drawn`() {
        var isFull = true
        val draws = ImageDraws { if (isFull) throw OutOfMemoryError() else Drawn.Anew(it) }
        val image = SealedImage(File(temporary.root, "1"), SealedImage.newKey(), 1)
        image.write("a picture".toByteArray().inputStream(), most = 100) { true }
        assertEquals(Drawn.Unread, draws.draws(image))
        isFull = false
        assertTrue(draws.draws(image) is Drawn.Anew)
    }

    private companion object {
        /** The smallest WebP there is, one dot of it, as Android writes none before version 11. */
        const val WEBP = "UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA"
    }
}
