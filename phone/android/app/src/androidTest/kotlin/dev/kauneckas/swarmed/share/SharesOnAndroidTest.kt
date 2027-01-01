package dev.kauneckas.swarmed.share

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import androidx.core.graphics.createBitmap
import androidx.core.graphics.get
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.page.holding
import dev.kauneckas.swarmed.page.logWith
import dev.kauneckas.swarmed.page.mark
import dev.kauneckas.swarmed.page.onMain
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import kotlin.math.abs
import kotlin.time.Duration.Companion.seconds
import kotlin.time.measureTimedValue

/**
 * What another app shares, with what only a real Android has: that app in a process and under a user id of
 * its own, what Android says of an open file, its decoders and its Keystore.
 */
@RunWith(AndroidJUnit4::class)
class SharesOnAndroidTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val others = OthersOnAndroid()

    /** Beside the app's own, which only one test here touches. */
    private val folder = File(app.noBackupFilesDir, "shares-of-a-test")
    private val disk = SharesDisk(folder, AndroidKeySafe(AndroidKeySafe.Key.Share))
    private val files = OthersFiles(app)

    @After
    fun leavesNothing() {
        folder.deleteRecursively()
        others.forgetsAll()
    }

    /** What came of the images at some addresses. */
    private class Taken(
        val came: ImageReads.Came,
        /** Those that the phone keeps, as they came. */
        val kept: List<ByteArray?>,
        /** The same as a page would get them. */
        val drawn: List<Drawn>,
    )

    private fun takes(
        vararg addresses: Uri,
        limits: ImageReads.Limits = ImageReads.Limits(),
        io: CoroutineDispatcher = Dispatchers.IO,
    ): Taken =
        runBlocking(io) {
            val share = disk.begins()
            val came = ImageReads(files, limits).reads(addresses.toList(), share, io)
            val kept = checkNotNull(share.isKept(null, came.images, Missed())) { "it is not kept" }
            val given = checkNotNull(disk.gives(kept.number)) { "it cannot be read" }
            Taken(came, given.images.map { it.read() }, given.images.map(ImageDraws()::draws))
        }

    @Test
    fun images_come_as_the_other_app_has_them_and_go_to_the_page_drawn_anew() {
        val photo = photo()
        val clear = createBitmap(40, 30).asFile(Bitmap.CompressFormat.PNG)
        val taken = takes(others.whole(photo), others.whole(clear))
        assertEquals(listOf(0, 1), taken.came.images)
        assertArrayEquals(photo, taken.kept[0])
        assertArrayEquals(clear, taken.kept[1])

        val upright = jpegOf(taken.drawn[0])
        assertEquals("it stands upright", HEIGHT to WIDTH, upright.size())
        assertColour("what was left is at the top", Color.RED, upright, HEIGHT / 2, WIDTH / 4)
        assertColour("the right at the bottom", Color.BLUE, upright, HEIGHT / 2, WIDTH * 3 / 4)
        assertTrue("the photo has its place", photo.holds(Camera.PLACE))
        assertFalse("which is in it no more", upright.holds(Camera.PLACE))
        assertFalse("nor anything else that a camera says", upright.holds("Exif".toByteArray()))
        assertColour("what lets through is white", Color.WHITE, jpegOf(taken.drawn[1]), 1, 1)
    }

    /** Nobody can tell from a pipe that ends too soon, before somebody looks into what came. */
    @Test
    fun one_that_stopped_in_the_middle_cannot_be_read_and_holds_up_no_other() {
        val photo = photo()
        val taken = takes(others.half(photo), others.whole(photo))
        assertEquals(listOf(0, 1), taken.came.images)
        assertArrayEquals(photo.copyOf(photo.size / 2), taken.kept[0])
        assertEquals(Drawn.Unread, taken.drawn[0])
        assertEquals(HEIGHT to WIDTH, jpegOf(taken.drawn[1]).size())
    }

    @Test
    fun one_that_never_ends_is_given_up() {
        val limits = ImageReads.Limits(timeOfOne = 2.seconds)
        val (taken, took) =
            measureTimedValue { takes(others.endless(), others.whole(photo()), limits = limits) }
        assertTrue("it was read for as long as it may take: $took", took >= limits.timeOfOne)
        assertEquals(1, taken.came.unread)
        assertEquals("the next one comes", listOf(1), taken.came.images)
    }

    /** More of them than there are threads to read on: closing what they wait for lets go of each. */
    @Test
    fun those_that_never_write_anything_keep_no_thread_from_the_next_one() {
        val limits = ImageReads.Limits(timeOfOne = 1.seconds)
        val silent = Array(5) { others.silent() }
        val taken = takes(*silent, others.whole(photo()), limits = limits)
        assertEquals(silent.size, taken.came.unread)
        assertEquals("the next one comes", listOf(silent.size), taken.came.images)
    }

    /** Android ends an app that holds on to one that has ended, and throws where one is just asked. */
    @Test
    fun an_app_that_ends_as_it_is_asked_leaves_this_one_and_the_rest_of_the_share() {
        val photo = photo()
        val (taken, took) =
            measureTimedValue { takes(others.whole(photo), others.ends(), others.whole(photo)) }
        assertEquals(1, taken.came.unread)
        assertEquals(listOf(0, 2), taken.came.images)
        assertArrayEquals(photo, taken.kept[1])
        assertTrue("nobody waited for it: $took", took < ImageReads.Limits().timeOfOne)
    }

    /** By what Android says of the open file: the address is the other app's, and that one may answer. */
    @Test
    fun a_file_of_this_app_is_refused_though_another_app_hands_it_over() {
        val own = File(app.noBackupFilesDir, "own-of-a-test")
        try {
            own.writeBytes(photo())
            val address = others.handed(own)
            val handed = checkNotNull(app.contentResolver.openInputStream(address))
            assertArrayEquals("it is handed over", own.readBytes(), handed.use { it.readBytes() })
            val taken = takes(others.handed(own), others.whole(photo()))
            assertEquals(1, taken.came.unread)
            assertEquals(listOf(1), taken.came.images)
        } finally {
            own.delete()
        }
    }

    /** By Android itself, and the app's own screens. */
    @Test
    fun what_is_shared_opens_the_app_and_waits_encrypted_until_it_is_dropped() {
        val shares = app.shares
        val words = mark()
        val photo = photo() + words.toByteArray()
        val text = mark()
        ActivityScenario.launch(MainActivity::class.java).use { main ->
            onMain { check(shares.waiting.value.first == null) { "something waits already" } }
            main.onActivity {
                it.startActivity(
                    Intent(Intent.ACTION_SEND_MULTIPLE)
                        .setClass(app, ShareReceived::class.java)
                        .setType("image/*")
                        .putExtra(Intent.EXTRA_TEXT, text)
                        .putParcelableArrayListExtra(
                            Intent.EXTRA_STREAM,
                            arrayListOf(others.whole(photo), others.whole(photo)),
                        ),
                )
            }
            until("it waits") { onMain { shares.waiting.value.first } != null }
            val share = checkNotNull(onMain { shares.waiting.value.first })
            try {
                assertEquals(true to 2, share.hasText to share.images)
                assertEquals(Missed(), share.missed)
                assertTrue("there is something of it", itsFiles().isNotEmpty())
                assertEquals("the text", emptyList<File>(), app.holding(text))
                assertEquals("an image", emptyList<File>(), app.holding(words))
                assertEquals("the log", emptyList<String>(), logWith(text, words))
            } finally {
                onMain { shares.drops(share.number) }
            }
            until("nothing of it is left") { itsFiles().isEmpty() }
            assertNull(onMain { shares.waiting.value.first })
        }
    }

    private fun itsFiles() =
        File(app.noBackupFilesDir, "share").walk().filter(File::isFile).toList()

    /** A photo that lies on its side, red on the left and blue on the right, and says where it was taken. */
    private fun photo(): ByteArray {
        val picture = createBitmap(WIDTH, HEIGHT)
        val row = IntArray(WIDTH) { if (it < WIDTH / 2) Color.RED else Color.BLUE }
        for (y in 0 until HEIGHT) picture.setPixels(row, 0, WIDTH, 0, y, WIDTH, 1)
        return Camera.takes(picture)
    }

    private fun ByteArray.holds(others: ByteArray) =
        toString(Charsets.ISO_8859_1).contains(others.toString(Charsets.ISO_8859_1))

    private fun jpegOf(drawn: Drawn): ByteArray = (drawn as Drawn.Anew).jpeg

    private fun ByteArray.picture(): Bitmap = BitmapFactory.decodeByteArray(this, 0, size)

    private fun ByteArray.size(): Pair<Int, Int> = picture().run { width to height }

    private fun assertColour(
        what: String,
        colour: Int,
        jpeg: ByteArray,
        x: Int,
        y: Int,
    ) {
        val seen = jpeg.picture()[x, y]
        val parts = listOf<(Int) -> Int>(Color::red, Color::green, Color::blue)
        assertTrue("$what: $seen", parts.all { abs(it(colour) - it(seen)) < NEARLY })
    }

    private companion object {
        const val WIDTH = 800
        const val HEIGHT = 600

        /** What a JPEG may change of a colour. */
        const val NEARLY = 12
    }
}
