package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** When a host last answered, as the screen says it and as the next start of the app knows it. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class AnsweredTest : StartsHosts() {
    private val began = now
    private val lost = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
    private val Started.link get() = rust.links.single()

    @Test
    fun `it is the time at which the link came up, and then the one at which it was lost`() =
        started { app ->
            app.pairs(studio)
            assertNull(app.onHost.answered.value)
            app.link.says(lost)
            assertNull("a try that failed is no answer", app.onHost.answered.value)

            app.link.says(up)
            assertEquals(began, app.onHost.answered.value)
            assertEquals(began, studio.kept()?.answeredAt)
            now += HOUR
            assertEquals("nothing is written while it is up", began, app.onHost.answered.value)
            app.link.says(lost)
            assertEquals(began + HOUR, app.onHost.answered.value)
            now += HOUR
            app.link.says(Standing.Reaching(null))
            assertEquals(began + HOUR, app.onHost.answered.value)

            val next = Started(this)
            assertEquals(began + HOUR, next.onHost.answered.value)
        }

    @Test
    fun `a link that rests, or that another takes the place of, was up until then`() =
        started { app ->
            app.pairs(studio)
            app.link.says(up)
            runCurrent()
            now += HOUR
            wanted.value = Wanted(isUp = false)
            assertEquals(began + HOUR, app.onHost.answered.value)

            wanted.value = Wanted(isUp = true, times = 1)
            app.link.says(up)
            runCurrent()
            now += HOUR
            app.pairs(mac, "Mac")
            runCurrent()
            assertEquals(began + 2 * HOUR, studio.kept()?.answeredAt)
            assertNull(mac.kept()?.answeredAt)
        }

    @Test
    fun `a disk that does not take it keeps nobody from the host`() =
        started { app ->
            app.pairs(studio)
            File(folder, folder.fileOf(studio) + ".new/x").mkdirs()
            app.link.says(up)
            assertEquals(up, app.onHost.link.value)
            assertEquals("the screen knows it", began, app.onHost.answered.value)
            assertNull(studio.kept()?.answeredAt)
        }

    @Test
    fun `it is gone with a host that is forgotten, and not written anew by the word itself`() =
        started { app ->
            app.pairs(studio)
            app.link.says(up)
            runCurrent()
            app.link.says(revoked)
            assertTrue(app.onHost.host.stands == Stands.NotPaired)
            assertNull(app.onHost.answered.value)
            assertNull(studio.kept()?.answeredAt)
        }

    private companion object {
        const val HOUR = 3_600_000L
    }
}
