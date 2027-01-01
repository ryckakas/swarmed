package dev.kauneckas.swarmed.share

import android.app.Application
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What the phone has of shares, whenever the app is killed. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class SharesDiskTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val safe = MadeUpSafe()
    private val folder by lazy { temporary.newFolder("share") }

    private fun SharesDisk.keeps(
        text: String? = null,
        vararg images: String,
        missed: Missed = Missed(),
    ): Share {
        val coming = begins()
        for ((number, image) in images.withIndex()) {
            coming.image(number).write(image.byteInputStream(), Long.MAX_VALUE) { true }
        }
        val kept = coming.isKept(text, images.indices.toList(), missed)
        coming.goes()
        return checkNotNull(kept)
    }

    private fun starts(there: File = folder) = SharesDisk(there, safe)

    private fun File.copy(name: String): File =
        File(temporary.root, name).also { copyRecursively(it) }

    private fun File.names() = list().orEmpty().sorted()

    private fun Share.inShort() = "$number: $hasText, $images"

    private fun SharesDisk.finds() = found().shares.map { it.inShort() }

    @Test
    fun `the next start finds what was kept, and what of it was missed`() {
        val missed = Missed(true, tooMany = 1, tooLarge = 2, unread = 3, hasOthers = true)
        val disk = starts()
        assertEquals("1: true, 2", disk.keeps("Water", "a", "b").inShort())
        assertEquals("2: false, 1", disk.keeps(null, "c", missed = missed).inShort())
        val found = starts().found()
        assertEquals(listOf("1: true, 2", "2: false, 1"), found.shares.map { it.inShort() })
        assertEquals(listOf(Missed(), missed), found.shares.map { it.missed })
        assertEquals("no page was given it", listOf(false, false), found.shares.map { it.isAgain })
        assertEquals(emptyList<Long>(), found.unread)
        assertEquals("the next is no other's", 3L, starts().apply { found() }.keeps("x").number)
    }

    @Test
    fun `whoever is given one has it as it came, and every start after that knows of it`() {
        val disk = starts()
        disk.keeps("Water", "a", "b")
        disk.keeps(null, "c")
        val given = checkNotNull(disk.gives(1))
        assertEquals("Water", given.text)
        assertEquals(listOf("a", "b"), given.images.map { String(checkNotNull(it.read())) })
        assertEquals(listOf(true, false), starts().found().shares.map { it.isAgain })
        assertNull(checkNotNull(disk.gives(2)).text)
        assertEquals("as often as it is wanted", "Water", disk.gives(1)?.text)
        assertNull(disk.gives(3))
    }

    @Test
    fun `one that cannot be read is given to nobody, and stays`() {
        val disk = starts()
        disk.keeps("Water")
        safe.replacesKey()
        assertNull(disk.gives(1))
        assertEquals(listOf("1"), folder.names())
        assertEquals(listOf(1L), starts().found().unread)
    }

    @Test
    fun `nothing in it can be read, and a text of any usual length looks like any other`() {
        starts().keeps("Water the roses", "a picture")
        starts(temporary.newFolder("other")).keeps("Hi")
        val files = folder.walk().filter(File::isFile).toList()
        assertEquals(listOf("0", "fresh", "record"), files.map { it.name }.sorted())
        for (file in files) {
            val text = String(file.readBytes(), Charsets.ISO_8859_1)
            assertFalse(file.name, "roses" in text || "picture" in text)
        }
        assertEquals("padded", 1, safe.lengths.distinct().size)
    }

    /** Every way in which files can be there before the folder has its name. */
    @Test
    fun `one that was only half written is none, and leaves the one before`() {
        starts().keeps("the first")
        val whole =
            starts(
                folder.copy("whole"),
            ).apply { found() }.keeps("the second", "a", "b").number
        val files = File(temporary.root, "whole/$whole").listFiles().orEmpty().toList()
        for (count in 0..files.size) {
            val half = folder.copy("half-$count")
            val coming = File(half, "coming-0").apply { mkdirs() }
            files.take(count).forEach { it.copyTo(File(coming, it.name)) }
            File(coming, "record.new").writeText("x")
            assertEquals("$count files", listOf("1: true, 0"), starts(half).finds())
            assertEquals(listOf("1"), half.names())
        }
    }

    @Test
    fun `one that was only half deleted is gone, and the newcomer has its place`() {
        starts().keeps("the first", "a", "b")
        starts().apply { found() }.keeps("the second")
        val files = File(folder, "1").names()
        for (count in 0..files.size) {
            val half = folder.copy("half-$count")
            val gone = File(half, "gone-1")
            assertTrue(File(half, "1").renameTo(gone))
            files.take(count).forEach { File(gone, it).delete() }
            assertEquals("$count files", listOf("2: true, 0"), starts(half).finds())
            assertEquals(listOf("2"), half.names())
        }
    }

    /** As when the app is killed after a newcomer has come and before the one that it replaces is gone. */
    @Test
    fun `of more than two the first and the last stay`() {
        val disk = starts()
        for (text in listOf(
            "the first",
            "a newcomer",
            "a newer one",
            "the newest",
        )) {
            disk.keeps(text)
        }
        assertEquals(listOf("1: true, 0", "4: true, 0"), starts().finds())
        assertEquals(listOf("1", "4"), folder.names())
    }

    @Test
    fun `one that is deleted leaves no file`() {
        val disk = starts()
        val (first, second) = disk.keeps("the first", "a") to disk.keeps("the second")
        disk.deletes(first.number)
        assertEquals(listOf("2"), folder.names())
        disk.deletes(second.number)
        disk.deletes(second.number)
        assertEquals(emptyList<String>(), folder.names())
    }

    @Test
    fun `one that cannot be read is said to be there, and stays until it is deleted`() {
        starts().keeps("the first")
        safe.replacesKey()
        val disk = starts()
        assertEquals(listOf(1L), disk.found().unread)
        assertEquals("2: true, 0", disk.keeps("the second").inShort())
        assertEquals(listOf(1L), starts().found().unread)
        assertEquals(listOf("2: true, 0"), starts().finds())
        disk.deletes(1)
        assertEquals(emptyList<Long>(), starts().found().unread)
    }

    @Test
    fun `a record that is cut short, or of a newer app, cannot be read`() {
        starts().keeps("the first", "a")
        val record = File(folder, "1/record")
        val whole = record.readBytes()
        for (length in listOf(0, 9, whole.size - 1)) {
            record.writeBytes(whole.copyOf(length))
            assertEquals("$length", listOf(1L), starts().found().unread)
        }
        val newer = """{"format":2,"text":"x","images":[],"key":""}""".toByteArray()
        record.writeBytes(checkNotNull(safe.seal(newer, "share".toByteArray())))
        assertEquals(listOf(1L), starts().found().unread)
        record.delete()
        assertEquals(listOf(1L), starts().found().unread)
    }

    @Test
    fun `where the phone encrypts nothing, or has no place, nothing is kept and nothing is left`() {
        val disk = starts()
        safe.seals = false
        assertNull(disk.begins().isKept("x", emptyList(), Missed()))
        safe.seals = true
        val noFolder = starts(temporary.newFile("a file"))
        assertNull(noFolder.begins().isKept("x", emptyList(), Missed()))
        noFolder.begins().goes()
        starts().found()
        assertEquals(emptyList<String>(), folder.names())
    }

    @Test
    fun `whatever else lies there is no share`() {
        starts().keeps("the first")
        for (name in listOf("0", "-1", "01", "1.new", "99999999999999999999", "x")) {
            File(folder, name).mkdirs()
        }
        assertEquals(listOf("1: true, 0"), starts().finds())
        assertEquals(listOf("1"), folder.names())
    }

    @Test
    fun `an image is written while it comes, and is there once the share is`() {
        starts().keeps(null, "a picture")
        val key = File(folder, "1/0")
        assertTrue(key.length() > 0)
        assertArrayEquals(arrayOf("0", "fresh", "record"), File(folder, "1").names().toTypedArray())
    }
}
