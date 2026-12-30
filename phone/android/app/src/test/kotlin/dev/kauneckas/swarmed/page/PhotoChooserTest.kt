package dev.kauneckas.swarmed.page

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.IntentCompat
import androidx.core.net.toUri
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import org.robolectric.shadows.ShadowLooper
import org.robolectric.shadows.ShadowToast
import java.io.File
import java.io.FileNotFoundException
import java.util.concurrent.TimeUnit

/** Every way in which a choice of photos can end, and what is left of it on the phone. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PhotoChooserTest {
    private val screen: Activity = Robolectric.buildActivity(Activity::class.java).setup().get()
    private val folder = File(screen.cacheDir, "camera")
    private val own = "${screen.packageName}.photos"
    private var screens = ScriptedScreens()
    private lateinit var chooser: PhotoChooser

    @Before
    fun opens() {
        // As it is made it forgets the folder of the test before, which androidx keeps for a process.
        checkNotNull(screen.contentResolver.acquireContentProviderClient(own)).close()
        chooser = shown()
    }

    @Test
    fun `one photo or several come from Android's own picker, pictures alone`() {
        val one = asks(PhotosWanted.One)
        assertPicks(most = 0)
        screens.ends(with = Intent().setData(photo(1)))
        assertEquals(listOf(photo(1)), one.got)

        val several = asks(PhotosWanted.Several)
        assertPicks(most = 20)
        screens.ends(with = picked(photo(2), photo(3)))
        assertEquals(listOf(photo(2), photo(3)), several.got)
        assertNothingLeft()
        assertSaid(null)
    }

    @Test
    fun `the camera is given one address to write to, and the page gets that one`() {
        val page = asks(PhotosWanted.Taken)
        val asked = screens.opened.single()
        assertEquals(MediaStore.ACTION_IMAGE_CAPTURE, asked.action)
        val address = asked.output()
        assertEquals(address, checkNotNull(asked.clipData).getItemAt(0).uri)
        val both = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        assertEquals(both, asked.flags and both)

        writes(address)
        // What else the camera says does not count.
        screens.ends(with = Intent().setData("file:///data/data/x".toUri()))
        assertEquals(listOf(address), page.got)
        val read = screen.contentResolver.openInputStream(address)?.use { it.readBytes() }
        assertArrayEquals(PICTURE, read)
        assertSaid(null)
    }

    @Test
    fun `a taken picture is gone ten minutes after the page got it, and each by its own time`() {
        takes()
        passes(minutes = 6)
        takes()
        assertEquals("both are there", 2, left().size)
        passes(minutes = 5)
        assertEquals("the first is gone", 1, left().size)
        passes(minutes = 5)
        assertNothingLeft()
    }

    @Test
    fun `the names of two pictures have nothing to do with each other`() {
        val (one, other) = List(2) { takes() }
        assertNotEquals(one, other)
    }

    @Test
    fun `whoever goes back gets nothing, and may ask again`() {
        for (wanted in PhotosWanted.entries) {
            val page = asks(wanted)
            // Some camera apps write first and ask then.
            if (wanted == PhotosWanted.Taken) writes(screens.opened.last().output())
            screens.ends(Activity.RESULT_CANCELED)
            assertNull("$wanted", page.got)
            assertNothingLeft()
        }
        assertEquals(PhotosWanted.entries.size, screens.opened.size)
        assertSaid(null)
        takes()
    }

    @Test
    fun `a camera that says yes and wrote nothing is told of`() {
        val none = asks(PhotosWanted.Taken)
        screens.ends()
        assertNull(none.got)
        assertSaid("No photo came from the camera.")

        val empty = asks(PhotosWanted.Taken)
        writes(screens.opened.last().output(), ByteArray(0))
        screens.ends()
        assertNull(empty.got)
        assertSaid("No photo came from the camera.")
        assertNothingLeft()
    }

    @Test
    fun `a phone without such an app says so, and the page may ask again`() {
        val lines =
            mapOf(
                PhotosWanted.Taken to "There is no camera app to take a photo with.",
                PhotosWanted.One to "There is nothing on this phone to choose photos with.",
                PhotosWanted.Several to "There is nothing on this phone to choose photos with.",
            )
        for (why in listOf(ActivityNotFoundException(), SecurityException())) {
            for ((wanted, line) in lines) {
                screens.refuses = why
                assertNull(asks(wanted).got)
                assertSaid(line)
                assertNothingLeft()
            }
        }
        screens.refuses = null
        takes()
    }

    @Test
    fun `what the page may not have opens nothing`() {
        assertNull(asks(null).got)
        assertEquals(emptyList<Intent>(), screens.opened)
        assertSaid(null)
    }

    /** Android may end this app behind the other. */
    @Test
    fun `it is said before another app is opened, and only then`() {
        val said = mutableListOf<Int>()
        chooser.close()
        chooser = PhotoChooser(screen, screens) { said += screens.opened.size }
        chooser.takesKey()
        asks(null)
        assertEquals(emptyList<Int>(), said)
        for (wanted in PhotosWanted.entries) {
            asks(wanted)
            screens.ends(Activity.RESULT_CANCELED)
        }
        assertEquals("each time before", PhotosWanted.entries.indices.toList(), said)
    }

    @Test
    fun `while one choice is open another gets nothing, and the first goes on`() {
        val first = asks(PhotosWanted.Taken)
        for (wanted in PhotosWanted.entries) assertNull(asks(wanted).got)
        assertFalse(first.isOver)
        assertEquals(1, screens.opened.size)
        writes(screens.opened.single().output())
        screens.ends()
        assertEquals(listOf(screens.opened.single().output()), first.got)
    }

    @Test
    fun `an address that is no other app's never reaches the page`() {
        val file = File(screen.noBackupFilesDir, "hosts").path
        val never =
            listOf(
                "file://$file",
                file,
                "http://example.com/a.jpg",
                "Content://media/1",
                "content:media/1",
                "content:///1",
                "content://$own/camera/a.jpg",
                "content://0@$own/camera/a.jpg",
                "content://0%40$own/camera/a.jpg",
                "content://a@0@$own/camera/a.jpg",
                "content://${own.replace(".", "%2E")}/camera/a.jpg",
                "content://${screen.packageName}.androidx-startup/a",
            )
        for (address in never) {
            val one = asks(PhotosWanted.One)
            screens.ends(with = Intent().setData(address.toUri()))
            assertNull(address, one.got)
            val several = asks(PhotosWanted.Several)
            screens.ends(with = picked(address.toUri(), photo(1), address.toUri()))
            assertEquals(address, listOf(photo(1)), several.got)
        }
    }

    @Test
    fun `an address of another user of the phone is one of another app's`() {
        val address = "content://10@media/picker/1".toUri()
        val page = asks(PhotosWanted.One)
        screens.ends(with = Intent().setData(address))
        assertEquals(listOf(address), page.got)
    }

    @Test
    fun `a yes without an address is nothing`() {
        for (wanted in listOf(PhotosWanted.One, PhotosWanted.Several)) {
            val page = asks(wanted)
            screens.ends()
            assertNull(page.got)
        }
        assertSaid(null)
    }

    @Test
    fun `a page that loads anew is waited for no more, and the user is told what became of it`() {
        for (wanted in PhotosWanted.entries) {
            val page = asks(wanted)
            chooser.pageGoes()
            assertNull(page.got)
            if (wanted == PhotosWanted.Taken) writes(screens.opened.last().output())
            screens.ends(with = Intent().setData(photo(1)))
            assertSaid(LOST)
            assertNothingLeft()
        }
        takes()
        chooser.pageGoes()
        assertNothingLeft()
        assertSaid(null)
    }

    @Test
    fun `nobody is told of what they went back from themselves`() {
        asks(PhotosWanted.Taken)
        chooser.pageGoes()
        screens.ends(Activity.RESULT_CANCELED)
        assertSaid(null)
    }

    @Test
    fun `a renderer that ends has the next page's chooser hear of it`() {
        val page = asks(PhotosWanted.Taken)
        val address = screens.opened.single().output()
        chooser.close()
        assertNull(page.got)
        writes(address)
        screens.ends()
        assertEquals("until there is a page again", 1, left().size)
        chooser = shown()
        assertNothingLeft()
        assertSaid(LOST)
        takes()
    }

    @Test
    fun `what a camera writes after the last page has closed goes too`() {
        asks(PhotosWanted.Taken)
        chooser.close()
        writes(screens.opened.single().output())
        passes(minutes = 11)
        assertNothingLeft()
    }

    @Test
    fun `a page that closes takes every picture with it`() {
        takes()
        takes()
        chooser.close()
        assertNothingLeft()
        chooser = shown()
        assertSaid(null)
        takes()
    }

    @Test
    fun `a page that comes before the last one has closed gets its photos`() {
        val before = follows()
        before.close()
        takes()
        val one = asks(PhotosWanted.One)
        screens.ends(with = Intent().setData(photo(1)))
        assertEquals(listOf(photo(1)), one.got)
        assertSaid(null)
    }

    @Test
    fun `what was taken for a page outlives the one before it`() {
        val before = follows()
        val address = takes()
        before.pageGoes()
        before.close()
        val read = screen.contentResolver.openInputStream(address)?.use { it.readBytes() }
        assertArrayEquals(PICTURE, read)
        chooser.close()
        assertNothingLeft()
    }

    @Test
    fun `the page before is answered once, and gets nothing any more`() {
        val waits = asks(PhotosWanted.Taken)
        val before = follows()
        assertNull(waits.got)
        for (wanted in PhotosWanted.entries) {
            val late = Waits().also { before.asks(wanted, it) }
            assertNull("$wanted", late.got)
        }
        before.pageGoes()
        before.close()
        assertNull("still the one answer", waits.got)
        assertEquals("nothing more has opened", 1, screens.opened.size)
        assertSaid(null)
    }

    @Test
    fun `what the camera took for the page before never reaches the next one`() {
        asks(PhotosWanted.Taken)
        val address = screens.opened.single().output()
        val before = follows()
        writes(address)
        screens.ends()
        assertSaid(LOST)
        assertNothingLeft()
        before.close()
        assertNotEquals(address, takes())
    }

    @Test
    fun `the key goes to the page that is shown, there and back, in either order`() {
        val first = follows()
        val second = chooser
        for (closesFirst in listOf(true, false)) {
            for ((goes, comes) in listOf(second to first, first to second)) {
                if (closesFirst) goes.letsGo()
                comes.takesKey()
                if (!closesFirst) goes.letsGo()
                assertNull(Waits().also { goes.asks(PhotosWanted.One, it) }.got)
                chooser = comes
                takes()
                val photos = asks(PhotosWanted.One)
                screens.ends(with = Intent().setData(photo(1)))
                assertEquals(listOf(photo(1)), photos.got)
            }
        }
        assertSaid(null)
    }

    @Test
    fun `one that is made for a page that waits takes the key from nobody, and nor does its end`() {
        val waits = PhotoChooser(screen, screens)
        takes()
        waits.letsGo()
        takes()
        waits.close()
        val photos = asks(PhotosWanted.One)
        screens.ends(with = Intent().setData(photo(1)))
        assertEquals(listOf(photo(1)), photos.got)
        assertSaid(null)
    }

    @Test
    fun `an open choice is answered with nothing as another host is shown, for good`() {
        for (wanted in PhotosWanted.entries) {
            val page = asks(wanted)
            val shown = follows()
            assertNull("$wanted", page.got)
            // The user goes back to the first host while the other screen is still open.
            shown.takesKey()
            if (wanted == PhotosWanted.Taken) writes(screens.opened.last().output())
            screens.ends(with = Intent().setData(photo(1)))
            assertNull("$wanted: there was one answer", page.got)
            assertSaid(LOST)
            assertNothingLeft()
            chooser.close()
            chooser = shown
            takes()
            chooser.pageGoes()
        }
    }

    @Test
    fun `what was taken for a page stays while it waits, whatever the other page does`() {
        val address = takes()
        val waits = follows()
        takes()
        chooser.pageGoes()
        assertEquals("its own alone", listOf(address.lastPathSegment), left().map { it.name })
        chooser.close()
        waits.takesKey()
        val read = screen.contentResolver.openInputStream(address)?.use { it.readBytes() }
        assertArrayEquals(PICTURE, read)
        waits.close()
        assertNothingLeft()
    }

    @Test
    fun `after Android has ended the app the result is dropped, whenever it comes`() {
        for (isLate in listOf(true, false)) {
            asks(PhotosWanted.Taken)
            val address = screens.opened.last().output()
            val before = chooser
            screens = screens.restarted()
            // It ended with the app, and with it went all that it knew of the picture.
            before.close()
            if (isLate) chooser = shown()
            writes(address)
            screens.ends()
            if (!isLate) chooser = shown()
            assertNothingLeft()
            assertSaid(LOST)
            takes()
            chooser.close()
            chooser = shown()
        }
    }

    @Test
    fun `no address is in the log, however it ends`() {
        val own = takes()
        asks(PhotosWanted.One)
        screens.ends(with = Intent().setData(photo(1)))
        asks(PhotosWanted.Taken)
        chooser.close()
        screens.ends(with = Intent().setData(photo(1)))
        chooser = shown()
        chooser.close()
        val names =
            listOf(
                own.lastPathSegment,
                screens.opened
                    .last()
                    .output()
                    .lastPathSegment,
            )
        val told = ShadowLog.getLogs().map { "${it.msg} ${it.throwable}" }
        for (name in names.filterNotNull() + photo(1).toString()) {
            assertEquals(emptyList<String>(), told.filter { name in it })
        }
    }

    @Test
    fun `the provider leads to that folder and to nothing else`() {
        for (path in listOf("../a", "..%2Fa", "%2e%2e/a", "../../no_backup/hosts/a")) {
            val address = "content://$own/camera/$path".toUri()
            val read = runCatching { screen.contentResolver.openInputStream(address) }
            assertTrue(path, read.exceptionOrNull() is SecurityException)
        }
        val gone = runCatching { screen.contentResolver.openInputStream(ownPhoto("none.jpg")) }
        assertTrue("$gone", gone.exceptionOrNull() is FileNotFoundException)
    }

    /** The chooser of a page whose host is shown. */
    private fun shown() = PhotoChooser(screen, screens).also { it.takesKey() }

    private fun asks(wanted: PhotosWanted?) = Waits().also { chooser.asks(wanted, it) }

    /** Has another page come, and gives the chooser of the one before, which nobody told yet. */
    private fun follows(): PhotoChooser {
        val before = chooser
        chooser = shown()
        return before
    }

    /** Has the camera take a picture, which the page gets, and gives its address. */
    private fun takes(): Uri {
        val page = asks(PhotosWanted.Taken)
        val address = screens.opened.last().output()
        writes(address)
        screens.ends()
        assertEquals(listOf(address), page.got)
        return address
    }

    private fun writes(
        address: Uri,
        picture: ByteArray = PICTURE,
    ) = checkNotNull(screen.contentResolver.openOutputStream(address)).use { it.write(picture) }

    private fun Intent.output(): Uri =
        checkNotNull(
            IntentCompat.getParcelableExtra(this, MediaStore.EXTRA_OUTPUT, Uri::class.java),
        )

    private fun picked(vararg photos: Uri) =
        Intent().apply {
            val all = photos.map(ClipData::Item)
            clipData = ClipData("", arrayOf("image/*"), all.first())
            all.drop(1).forEach { clipData?.addItem(it) }
        }

    private fun assertPicks(most: Int) {
        val asked = screens.opened.last()
        assertEquals("android.provider.action.PICK_IMAGES", asked.action)
        assertEquals("image/*", asked.type)
        assertEquals(most, asked.getIntExtra("android.provider.extra.PICK_IMAGES_MAX", 0))
    }

    private fun passes(minutes: Long) = ShadowLooper.idleMainLooper(minutes, TimeUnit.MINUTES)

    private fun left(): List<File> = folder.listFiles().orEmpty().toList()

    private fun assertNothingLeft() = assertEquals(emptyList<File>(), left())

    /** Whether the user was told [line], and nothing else, since this was last asked. */
    private fun assertSaid(line: String?) {
        ShadowLooper.idleMainLooper()
        assertEquals(line, ShadowToast.getTextOfLatestToast())
        assertEquals(if (line == null) 0 else 1, ShadowToast.shownToastCount())
        ShadowToast.reset()
    }

    private fun photo(number: Int) = "content://media/picker/0/a/media/$number".toUri()

    private fun ownPhoto(name: String) = "content://$own/camera/$name".toUri()

    private companion object {
        val PICTURE = ByteArray(1_000) { it.toByte() }
        const val LOST = "The screens changed meanwhile, so no photo was added. Choose again."
    }
}
