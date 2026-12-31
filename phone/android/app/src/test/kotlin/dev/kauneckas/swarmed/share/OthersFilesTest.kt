package dev.kauneckas.swarmed.share

import android.app.Application
import android.net.Uri
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.os.Process
import android.system.OsConstants
import android.system.StructStat
import androidx.core.net.toUri
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import java.io.FileDescriptor

/** What another app can have the app open by an address, and what it cannot. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class OthersFilesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val app: Application = RuntimeEnvironment.getApplication()
    private val others by lazy { Others(temporary.root) }
    private val looked = mutableListOf<FileDescriptor>()
    private var isOpen: StructStat = Others.open()
    private val files =
        OthersFiles(app) {
            looked += it
            isOpen
        }

    private fun read(address: Uri): ByteArray? =
        files.open(address, CancellationSignal())?.use { it.readBytes() }

    @Test
    fun `it reads a file of another app's, and what that writes into a pipe or a socket`() {
        val photo = others.shares("photo", PHOTO)
        for (kind in listOf(OsConstants.S_IFREG, OsConstants.S_IFIFO, OsConstants.S_IFSOCK)) {
            isOpen = Others.open(kind)
            assertArrayEquals(PHOTO, read(photo))
        }
    }

    @Test
    fun `it opens nothing of its own, however the address is written`() {
        val own = File(app.noBackupFilesDir, "hosts").apply { writeBytes(PHOTO) }
        val authority = "${app.packageName}.photos"
        val addresses =
            listOf(
                "content://$authority/camera/x.jpg",
                "content://0@$authority/camera/x.jpg",
                "content://$authority@$authority/camera/x.jpg",
                "content://${Others.AUTHORITY}@$authority/camera/x.jpg",
                "content://0%40$authority/camera/x.jpg",
                "content://a@b@$authority/camera/x.jpg",
                "file://${own.path}",
                "file:///proc/self/fd/3",
                "FILE://${own.path}",
                "content:${own.path}",
                "content:///${own.path}",
                "content://@/${own.path}",
                "android.resource://${app.packageName}/raw/x",
                "https://example.com/x.jpg",
                own.path,
                "",
            )
        for (address in addresses) assertNull(address, read(address.toUri()))
        assertTrue("nothing was even opened", looked.isEmpty())
    }

    /** As when another app answers with what it got from this one, or by a way that nobody thought of. */
    @Test
    fun `whatever the address, it reads nothing that belongs to this app`() {
        isOpen = Others.open(owner = Process.myUid())
        assertNull(read(others.shares("detour", PHOTO)))
        assertEquals(1, looked.size)
    }

    @Test
    fun `it reads no folder and no device`() {
        val photo = others.shares("photo", PHOTO)
        val kinds = listOf(OsConstants.S_IFDIR, OsConstants.S_IFCHR, OsConstants.S_IFBLK)
        for (kind in kinds) {
            isOpen = Others.open(kind)
            assertNull("$kind", read(photo))
        }
    }

    @Test
    fun `what it does not read it closes, also where it cannot even be looked at`() {
        val given = mutableListOf<ParcelFileDescriptor>()
        val photo =
            others.shares("photo") { others.file("photo", PHOTO).also { given += it } }
        val thrown =
            OthersFiles(app) { throw IllegalStateException("made up") }.let { looks ->
                runCatching { looks.open(photo, CancellationSignal()) }.exceptionOrNull()
            }
        assertTrue("$thrown", thrown is IllegalStateException)
        isOpen = Others.open(OsConstants.S_IFDIR)
        assertNull(read(photo))
        isOpen = Others.open()
        assertArrayEquals(PHOTO, read(photo))
        assertEquals(listOf(false, false, false), given.map { it.fileDescriptor.valid() })
    }

    @Test
    fun `an app that has nothing there gives nothing`() {
        assertNull(read(others.shares("nothing") { null }))
        assertNull("no such app", read("content://dev.nobody/x".toUri()))
    }

    private companion object {
        val PHOTO = "a photo".toByteArray()
    }
}
