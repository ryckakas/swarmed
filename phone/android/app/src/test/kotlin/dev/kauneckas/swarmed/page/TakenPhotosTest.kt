package dev.kauneckas.swarmed.page

import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.ScriptedApp
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLooper
import org.robolectric.shadows.ShadowSystemClock
import java.io.File
import java.time.Duration
import java.util.concurrent.TimeUnit

/** How long a picture of the camera's stays, whatever Android does with the app meanwhile. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class TakenPhotosTest {
    private val app = ApplicationProvider.getApplicationContext<ScriptedApp>()
    private val folder = File(app.cacheDir, "camera").apply { mkdirs() }

    /** Android can end the app while the camera is open, which then writes for nobody. */
    @Test
    fun `none outlives a start of the app`() {
        taken("a.jpg")
        taken("b.jpg")
        app.onCreate()
        assertEquals(emptySet<String>(), left())
    }

    @Test
    fun `its time goes on while the phone sleeps, and is looked at as the app comes back`() {
        val photos = TakenPhotos(app)
        app.screensInFront(1)
        photos.goesLater(taken("first.jpg"))
        app.screensInFront(-1)
        sleeps(minutes = 6)
        photos.goesLater(taken("second.jpg"))
        sleeps(minutes = 5)
        assertEquals("no message comes meanwhile", setOf("first.jpg", "second.jpg"), left())
        app.screensInFront(1)
        assertEquals("only one had ten minutes", setOf("second.jpg"), left())
        sleeps(minutes = 5)
        app.screensInFront(-1)
        assertEquals("nothing is looked at as it goes", setOf("second.jpg"), left())
        app.screensInFront(1)
        assertEquals(emptySet<String>(), left())
    }

    /** The camera can be open for longer than that, and its page is gone by then. */
    @Test
    fun `one that is written after its time is over goes as the app comes back`() {
        app.screensInFront(1)
        val photo = TakenPhoto(File(folder, "late.jpg"), Uri.EMPTY)
        TakenPhotos(app).goesLater(photo)
        app.screensInFront(-1)
        ShadowLooper.idleMainLooper(TakenPhotos.LONGEST.inWholeMinutes + 1, TimeUnit.MINUTES)
        photo.file.writeText("a picture")
        app.screensInFront(1)
        assertEquals(emptySet<String>(), left())
    }

    private fun taken(name: String) =
        TakenPhoto(File(folder, name).apply { writeText("a picture") }, Uri.EMPTY)

    /** The clock that messages go by stands still then. */
    private fun sleeps(minutes: Long) {
        ShadowSystemClock.simulateDeepSleep(Duration.ofMinutes(minutes))
        ShadowLooper.idleMainLooper()
    }

    private fun left(): Set<String> = folder.list().orEmpty().toSet()
}
