package dev.kauneckas.swarmed.page

import android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK
import android.app.Activity
import android.app.Instrumentation.ActivityMonitor
import android.app.Instrumentation.ActivityResult
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Collections
import java.util.UUID
import kotlin.random.Random

/**
 * That a photo reaches the page as it is, though the page may read no address of the phone's by itself,
 * and that nothing of it stays. Android's picker and the camera app do not open here, but for one
 * test that needs the picker open. The others do what the user would do there, with pictures that they
 * draw.
 */
@RunWith(AndroidJUnit4::class)
class PhotosOnAndroidTest : ShowsThePage() {
    private val folder = File(app.cacheDir, "camera")

    /** What the test has put among the phone's own pictures. */
    private val inGallery = mutableListOf<Uri>()

    /** Which of Android's screens were asked for, in order. */
    private val opened = Collections.synchronizedList(mutableListOf<String?>())

    /** What comes of the one that is asked for next, or null for it to open. */
    @Volatile
    private var user: (Intent) -> ActivityResult? = { GOES_BACK }

    private val monitor =
        object : ActivityMonitor() {
            override fun onStartActivity(intent: Intent): ActivityResult? {
                opened += intent.action
                return user(intent)
            }
        }

    @Before
    fun shows() {
        showPage()
        instrumentation.addMonitor(monitor)
    }

    @After
    fun leavesNothing() {
        instrumentation.removeMonitor(monitor)
        inGallery.forEach { app.contentResolver.delete(it, null, null) }
    }

    @Test
    fun the_page_reads_the_very_bytes_that_the_camera_wrote() {
        val picture = drawn()
        assertEquals(listOf(measure(picture)), takes(picture))
        assertEquals(listOf<String?>(MediaStore.ACTION_IMAGE_CAPTURE), opened)
    }

    @Test
    fun the_page_reads_the_very_bytes_of_what_was_picked() {
        val pictures = List(3) { drawn() }
        val addresses = pictures.map(::putInGallery)

        user = { ActivityResult(Activity.RESULT_OK, Intent().setData(addresses[0])) }
        assertEquals(listOf(measure(pictures[0])), seenAfter("one", 1))

        val all = ClipData.newRawUri("", addresses[0])
        addresses.drop(1).forEach { all.addItem(ClipData.Item(it)) }
        user = { ActivityResult(Activity.RESULT_OK, Intent().apply { clipData = all }) }
        assertEquals(pictures.map(::measure), seenAfter("several", pictures.size))
        assertEquals("nothing is copied", emptyList<File>(), left())
    }

    @Test
    fun nothing_opens_without_a_touch() {
        for (kind in KINDS) {
            offers(kind)
            web.says("document.getElementById('place').firstChild.click()")
        }
        Thread.sleep(A_MOMENT)
        assertEquals(emptyList<String?>(), opened)
    }

    @Test
    fun whoever_goes_back_can_choose_again() {
        val goesBack = user
        for (kind in KINDS + KINDS) {
            // Some camera apps write first and ask then.
            user = if (kind == "camera") writes(drawn(), Activity.RESULT_CANCELED) else goesBack
            assertEquals(listOf("no photo"), seenAfter(kind, 1))
            assertEquals("nothing is left of $kind", emptyList<File>(), left())
        }
        assertEquals(2 * KINDS.size, opened.size)
        val picture = drawn()
        assertEquals(listOf(measure(picture)), takes(picture))
    }

    @Test
    fun photos_can_be_chosen_again_after_a_load_anew_behind_the_open_picker() {
        user = { null }
        offers("several")
        touch()
        until("the picker is open") { rule.scenario.state != Lifecycle.State.RESUMED }
        loadsAnew()
        instrumentation.uiAutomation.performGlobalAction(GLOBAL_ACTION_BACK)
        until("the app is in front") { rule.scenario.state == Lifecycle.State.RESUMED }
        val picture = drawn()
        assertEquals(listOf(measure(picture)), takes(picture))
    }

    @Test
    fun the_shown_page_gets_photos_after_a_web_view_was_made_for_one_that_waits() {
        val profile = PageFiles.nameOf(HostId(ByteArray(32) { 2 }))
        val android = AndroidWeb(app)
        assertTrue(runBlocking { android.shutOff() })
        lateinit var waits: HostView
        rule.scenario.onActivity {
            waits = android.open(it, profile, shown.page.loads())
            waits.isAt(Place.Waits)
        }
        val pictures = List(2) { drawn() }
        assertEquals(listOf(measure(pictures[0])), takes(pictures[0]))
        onMain { waits.close() }
        assertEquals(listOf(measure(pictures[1])), takes(pictures[1]))
    }

    @Test
    fun no_picture_is_left_once_the_page_has_loaded_anew() {
        takes(drawn())
        assertEquals(1, left().size)
        onMain { web.reload() }
        until("the picture is gone") { left().isEmpty() }
    }

    @Test
    fun no_picture_is_left_once_the_page_has_closed() {
        takes(drawn())
        assertEquals(1, left().size)
        // The test closes the app by a screen of its own, which is to open.
        instrumentation.removeMonitor(monitor)
        rule.scenario.close()
        until("the picture is gone") { left().isEmpty() }
    }

    @Test
    fun no_picture_is_left_once_the_app_has_forgotten_the_host() {
        takes(drawn())
        assertEquals(1, left().size)
        closePage()
        until("the picture is gone") { left().isEmpty() }
    }

    /** Has the page load itself anew, and waits until it is there, in the same WebView or another. */
    private fun loadsAnew() {
        val before = web
        onMain { before.reload() }
        until("the page has loaded anew") {
            val now = onMain { runCatching { web }.getOrNull() }
            now != null && (now != before || drew() > 1)
        }
        untilSeen()
    }

    /** Has the camera write [picture], and gives what the page then has. */
    private fun takes(picture: ByteArray): List<String> {
        user = writes(picture, Activity.RESULT_OK)
        return seenAfter("camera", 1)
    }

    /** What a camera app does that writes [picture] and then ends with this [code]. */
    private fun writes(
        picture: ByteArray,
        code: Int,
    ): (Intent) -> ActivityResult =
        { asked ->
            val extra = MediaStore.EXTRA_OUTPUT
            val to = checkNotNull(IntentCompat.getParcelableExtra(asked, extra, Uri::class.java))
            write(picture, to)
            ActivityResult(code, null)
        }

    private fun offers(kind: String) {
        web.says("offer('photo', '$kind')")
        web.until("isShown")
    }

    /** Touches the button for photos of this [kind], and gives what the page has by it, [count] in all. */
    private fun seenAfter(
        kind: String,
        count: Int,
    ): List<String> {
        offers(kind)
        web.says("seen.length = 0")
        touch()
        web.until("seen.length === $count")
        return web.says("seen").split(",")
    }

    private fun left(): List<File> = folder.listFiles().orEmpty().toList()

    /** As the page says it of what it has read. */
    private fun measure(picture: ByteArray) = "${picture.size} ${sha256(picture)}"

    /** A picture like no other, and as large as a small photo. */
    private fun drawn(): ByteArray {
        val colours = IntArray(WIDTH * HEIGHT) { Random.nextInt() }
        val picture = Bitmap.createBitmap(colours, WIDTH, HEIGHT, Bitmap.Config.ARGB_8888)
        val bytes = ByteArrayOutputStream()
        picture.compress(Bitmap.CompressFormat.JPEG, QUALITY, bytes)
        return bytes.toByteArray()
    }

    private fun putInGallery(picture: ByteArray): Uri {
        val about =
            ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, "swarmed-test-${UUID.randomUUID()}.jpg")
                put(MediaStore.MediaColumns.MIME_TYPE, "image/jpeg")
            }
        val gallery = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        val address = checkNotNull(app.contentResolver.insert(gallery, about))
        inGallery += address
        write(picture, address)
        return address
    }

    private fun write(
        picture: ByteArray,
        to: Uri,
    ) = checkNotNull(app.contentResolver.openOutputStream(to)).use { it.write(picture) }

    private companion object {
        val GOES_BACK = ActivityResult(Activity.RESULT_CANCELED, null)
        val KINDS = listOf("one", "several", "camera")
        const val WIDTH = 1_200
        const val HEIGHT = 900
        const val QUALITY = 90

        /** Longer than a screen takes to be asked for. */
        const val A_MOMENT = 500L
    }
}
