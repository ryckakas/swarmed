package dev.kauneckas.swarmed.share

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import kotlin.random.Random

/** One image on the disk: whole, or not there. */
class SealedImageTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val file by lazy { File(temporary.root, "0") }
    private val key = SealedImage.newKey()
    private val image by lazy { SealedImage(file, key, 0) }

    private fun SealedImage.writes(
        bytes: ByteArray,
        most: Long = Long.MAX_VALUE,
    ) = write(bytes.inputStream(), most) { true }

    @Test
    fun `it is read as it was written, whatever its size`() {
        val sizes = listOf(1, 2, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE, 2 * PIECE + 77)
        for (size in sizes) {
            val bytes = Random.nextBytes(size)
            assertEquals("$size", Took.Whole, image.writes(bytes))
            assertArrayEquals("$size", bytes, image.read())
        }
    }

    /** As from another app over a pipe. */
    @Test
    fun `it does not matter in how many steps it comes`() {
        val bytes = Random.nextBytes(PIECE + 5)
        val slow =
            object : InputStream() {
                private val from = bytes.inputStream()

                override fun read() = from.read()

                override fun read(
                    into: ByteArray,
                    at: Int,
                    most: Int,
                ) = from.read(into, at, most.coerceAtMost(4_097))
            }
        assertEquals(Took.Whole, image.write(slow, Long.MAX_VALUE) { true })
        assertArrayEquals(bytes, image.read())
    }

    @Test
    fun `nothing of it can be seen on the disk`() {
        image.writes(ByteArray(3 * PIECE))
        val bytes = file.readBytes()
        val rows =
            (bytes.indices step ROW).map {
                bytes.copyOfRange(
                    it,
                    minOf(it + ROW, bytes.size),
                )
            }
        assertEquals("no two rows alike", rows.size, rows.map { it.toList() }.toSet().size)
    }

    @Test
    fun `one that has more bytes than it may is too large, and one with as many is not`() {
        val bytes = Random.nextBytes(PIECE + 1)
        assertEquals(Took.Whole, image.writes(bytes, most = PIECE + 1L))
        assertEquals(Took.TooLarge, image.writes(bytes, most = PIECE.toLong()))
        assertEquals(Took.TooLarge, image.writes(bytes, most = 0))
    }

    @Test
    fun `an empty one is none`() {
        assertEquals(Took.Unread, image.writes(ByteArray(0)))
    }

    @Test
    fun `one that breaks off is none, and nor is one that nobody wants any more`() {
        val breaks =
            object : InputStream() {
                override fun read(): Int = throw IOException("the other app is gone")
            }
        assertEquals(Took.Unread, image.write(breaks, Long.MAX_VALUE) { true })
        assertEquals(Took.Unread, image.write(ByteArray(9).inputStream(), 9) { false })
    }

    @Test
    fun `where the disk takes nothing that is said, and not that the image cannot be read`() {
        val nowhere = SealedImage(File(temporary.root, "no such folder/0"), key, 0)
        assertEquals(Took.NotKept, nowhere.writes(ByteArray(9)))
    }

    @Test
    fun `a file that was cut short is noticed, also between two pieces`() {
        image.writes(Random.nextBytes(2 * PIECE + 9))
        val whole = file.length()
        val between = 2L * (PIECE + AROUND)
        for (length in listOf(
            whole - 1,
            between + 28,
            between + 1,
            between,
            between - 1,
            28,
            5,
            0,
        )) {
            RandomAccessFile(file, "rw").use { it.setLength(length) }
            assertNull("$length", image.read())
        }
        image.delete()
        assertFalse(file.exists())
        assertNull(image.read())
    }

    @Test
    fun `it opens with the key of its share alone, as the image that it is, and in its order`() {
        image.writes(Random.nextBytes(2 * PIECE))
        assertNull("another share's", SealedImage(file, SealedImage.newKey(), 0).read())
        assertNull("another image", SealedImage(file, key, 1).read())
        assertNotNull(image.read())

        val bytes = file.readBytes()
        val half = bytes.size / 2
        file.writeBytes(bytes.drop(half).toByteArray() + bytes.take(half))
        assertNull("the pieces are swapped", image.read())
        file.writeBytes(bytes.also { it[half + 40]++ })
        assertNull("one bit is another", image.read())
        assertTrue(file.exists())
    }

    private companion object {
        const val PIECE = 1024 * 1024
        const val AROUND = 28
        const val ROW = 16
    }
}
