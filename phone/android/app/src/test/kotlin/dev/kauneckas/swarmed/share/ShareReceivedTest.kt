package dev.kauneckas.swarmed.share

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Parcelable
import android.text.SpannableString
import android.text.style.URLSpan
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.core.net.toUri
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.CountDownLatch

/** What comes of what another app sends, whatever that is. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class ShareReceivedTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    @get:Rule
    val temporary = TemporaryFolder()

    private val app = ApplicationProvider.getApplicationContext<ScriptedApp>()
    private val others by lazy { Others(temporary.root) }
    private val goesOn = CountDownLatch(1)

    /** An image that comes only once [goesOn] has it. */
    private val slow by lazy {
        others.shares("slow") {
            goesOn.await()
            others.file("slow", "a picture".toByteArray())
        }
    }

    @Before
    fun `nothing is locked and nothing waits`() {
        assertNull(app.shares.waiting.value.first)
    }

    private fun sends(
        type: String? = "text/plain",
        action: String = Intent.ACTION_SEND,
        extras: Intent.() -> Unit = {},
    ) = Intent(action).setType(type).apply(extras)

    private fun Intent.text(text: CharSequence) = putExtra(Intent.EXTRA_TEXT, text)

    private fun opens(intent: Intent): ActivityController<ShareReceived> =
        Robolectric.buildActivity(ShareReceived::class.java, intent).create()

    /** What was opened since this was asked last, by whichever screen. */
    private fun opened(): Intent? = shadowOf(app).nextStartedActivity

    @Test
    fun `a text is taken with nothing to see, and the app is opened as its icon does`() {
        val screen = opens(sends { text("https://example.com") })
        assertTrue(screen.get().isFinishing)
        assertNull("nothing is drawn", shadowOf(screen.get()).contentView)
        val opened = checkNotNull(opened())
        assertEquals(MainActivity::class.java.name, opened.component?.className)
        assertEquals(Intent.ACTION_MAIN, opened.action)
        assertEquals(setOf(Intent.CATEGORY_LAUNCHER), opened.categories)
        assertEquals("a scanner that is open stays", Intent.FLAG_ACTIVITY_NEW_TASK, opened.flags)
        assertEquals(
            true,
            app.shares.waiting.value.first
                ?.hasText,
        )
    }

    /** What else there is could lead somewhere, or is of nobody's interest. */
    @Test
    fun `nothing of what was sent is passed on, and what is not a text or an image is not read`() {
        val sent =
            sends {
                text("Water")
                putExtra(Intent.EXTRA_SUBJECT, "a subject")
                putExtra(Intent.EXTRA_INTENT, Intent("evil"))
                putExtra(Intent.EXTRA_STREAM, others.shares("notes.txt", "x".toByteArray()))
                setClipData(ClipData.newRawUri("a label", others.shares("clip", "x".toByteArray())))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        opens(sent)
        val opened = checkNotNull(opened())
        assertNull(opened.extras)
        assertNull(opened.data)
        assertNull(opened.type)
        assertNull(opened.clipData)
        assertNull(opened.selector)
        assertEquals(emptyList<Uri>(), others.asked)
        val waits = checkNotNull(app.shares.waiting.value.first)
        assertTrue(waits.hasText)
        assertEquals(0, waits.images)
        assertNull(app.shares.said.value)
    }

    @Test
    fun `a text loses its styles`() {
        val styled = SpannableString("Water").apply { setSpan(URLSpan("https://x"), 0, 5, 0) }
        val came = checkNotNull(sends { text(styled) }.shared())
        assertEquals("Water", came.text)
    }

    @Test
    fun `a file that is no image is not opened, and it is said what the app takes`() {
        for (type in listOf("text/plain", "application/pdf", "video/mp4", "*/*", "", null)) {
            val file = others.shares("file", "x".toByteArray())
            val screen = opens(sends(type) { putExtra(Intent.EXTRA_STREAM, file) })
            assertTrue("$type", screen.get().isFinishing)
            assertEquals("$type", Said(Said.Became.Nothing), app.shares.said.value)
            app.shares.knows()
            assertEquals("$type", emptyList<Uri>(), others.asked)
        }
    }

    @Test
    fun `an image comes with the text beside it, and several do`() {
        val (one, two) = "content://a/1".toUri() to "content://a/2".toUri()
        val single =
            sends("image/png") {
                text("Look")
                putExtra(Intent.EXTRA_STREAM, one)
            }
        val several =
            sends("image/*", Intent.ACTION_SEND_MULTIPLE) {
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(one, two))
            }
        assertEquals("Look" to listOf(one), single.shared()?.let { it.text to it.images })
        assertEquals(null to listOf(one, two), several.shared()?.let { it.text to it.images })
    }

    @Test
    fun `what is of another kind than it should be counts as nothing`() {
        val wrong =
            listOf<Bundle.() -> Unit>(
                { putInt(Intent.EXTRA_TEXT, 1) },
                { putSerializable(Intent.EXTRA_TEXT, File("x")) },
                { putCharSequenceArrayList(Intent.EXTRA_TEXT, arrayListOf("a", "b")) },
                { putString(Intent.EXTRA_STREAM, "content://a/1") },
                { putParcelable(Intent.EXTRA_STREAM, Intent("evil")) },
                {
                    putParcelableArrayList(
                        Intent.EXTRA_STREAM,
                        arrayListOf<Parcelable>(Intent("evil")),
                    )
                },
                { putStringArrayList(Intent.EXTRA_STREAM, arrayListOf("content://a/1")) },
            )
        for (action in listOf(Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE)) {
            for ((number, extra) in wrong.withIndex()) {
                val came = sends("image/*", action) { putExtras(Bundle().apply(extra)) }.shared()
                assertEquals(
                    "$action, $number",
                    null to emptyList<Uri>(),
                    came?.let { it.text to it.images },
                )
            }
        }
    }

    @Test
    fun `whatever is no share ends at once, and opens nothing`() {
        for (action in listOf(Intent.ACTION_VIEW, Intent.ACTION_MAIN, "swarmed", "")) {
            val screen = opens(sends(action = action) { text("Water") })
            assertTrue(action, screen.get().isFinishing)
            assertNull(action, opened())
        }
        assertTrue(opens(Intent()).get().isFinishing)
        assertNull(app.shares.waiting.value.first)
        assertNull(app.shares.said.value)
    }

    private fun sharesSlowly() =
        opens(sends("image/png") { putExtra(Intent.EXTRA_STREAM, slow) }).start().resume().visible()

    private fun isOver(screen: ActivityController<ShareReceived>) {
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.waitForIdle()
            screen.get().isFinishing
        }
    }

    @Test
    fun `it stays while images are read, says nothing of them, and then the app opens`() {
        val screen = sharesSlowly()
        compose.onNodeWithText("Taking it over").assertExists()
        assertFalse(screen.get().isFinishing)
        assertNull(opened())
        goesOn.countDown()
        isOver(screen)
        assertEquals(MainActivity::class.java.name, opened()?.component?.className)
        assertEquals(
            1,
            app.shares.waiting.value.first
                ?.images,
        )
    }

    @Test
    fun `Stop and Back end it, nothing is kept and the app is not opened`() {
        val ways =
            listOf<(ShareReceived) -> Unit>(
                { compose.onNodeWithText("Stop").performClick() },
                { compose.runOnUiThread { it.onBackPressedDispatcher.onBackPressed() } },
            )
        for (ends in ways) {
            val screen = sharesSlowly()
            ends(screen.get())
            isOver(screen)
            assertNull(opened())
        }
        goesOn.countDown()
        compose.waitForIdle()
        assertNull(app.shares.waiting.value.first)
        assertNull(app.shares.said.value)
        assertEquals(emptyList<String>(), kept())
    }

    private fun kept() = File(app.noBackupFilesDir, "share").list().orEmpty().toList()

    @Test
    fun `once it is gone nothing more is read, and what comes anew begins again`() {
        val first = sharesSlowly()
        val saved = Bundle()
        first
            .pause()
            .saveInstanceState(saved)
            .stop()
            .destroy()
        compose.waitForIdle()
        assertEquals(emptyList<String>(), kept())
        goesOn.countDown()
        val intent = first.get().intent
        val again = Robolectric.buildActivity(ShareReceived::class.java, intent).create(saved)
        again.start().resume().visible()
        isOver(again)
        assertEquals(
            1,
            app.shares.waiting.value.first
                ?.images,
        )
        assertNull(app.shares.waiting.value.next)
    }

    @Test
    fun `one that was taken is not taken again as Android makes its screen anew`() {
        goesOn.countDown()
        val first = sharesSlowly()
        isOver(first)
        checkNotNull(opened())
        val saved = Bundle()
        first.pause().saveInstanceState(saved)
        val again = Robolectric.buildActivity(ShareReceived::class.java, first.get().intent)
        assertTrue(again.create(saved).get().isFinishing)
        assertNull(opened())
        assertNull(app.shares.waiting.value.next)
    }

    @Test
    fun `a newer one ends it, and that one alone opens the app`() {
        val first = sharesSlowly()
        opens(sends { text("Water") })
        assertEquals(MainActivity::class.java.name, opened()?.component?.className)
        isOver(first)
        assertNull(opened())
        goesOn.countDown()
        assertEquals(
            0,
            app.shares.waiting.value.first
                ?.images,
        )
    }

    /** Whoever has left it finds the share in the app, which comes before nobody by itself. */
    @Test
    fun `behind another app it ends without opening anything`() {
        val screen = sharesSlowly().pause().stop()
        goesOn.countDown()
        isOver(screen)
        assertNull(opened())
        assertEquals(
            1,
            app.shares.waiting.value.first
                ?.images,
        )
    }

    @Test
    fun `the lock never hears of it`() {
        app.lock.turnOn()
        val screen = sharesSlowly()
        assertFalse(app.lock.isInFront.value)
        assertFalse(app.lock.inUse.value)
        goesOn.countDown()
        isOver(screen)
        screen.pause().stop().destroy()
        assertFalse(app.lock.isInFront.value)
    }
}
