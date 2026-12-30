package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.atomic.AtomicInteger
import kotlin.random.Random
import kotlin.time.Duration.Companion.seconds

/** The same on the threads that the app really has, where nothing waits for its turn. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ManyThreadsTest {
    @get:Rule
    val temporary = TemporaryFolder()

    /** The host never goes back to one of them: `Fetching` says what it could not notice then. */
    private val versions = List(CHANGES) { MadeUpUi("version-$it", more = 2) }
    private val read = AtomicInteger()

    @Test
    fun `pages come and go while the host changes its version, and none is ever mixed`() =
        onThreads { ui ->
            val host = ScriptedUiHost(versions.first())
            host.instead = {
                delay(Random.nextLong(2))
                null
            }
            val following = launch { ui.follow(host.link, host) }
            val pages = launch { repeat(4) { launch { showPages(ui) } } }
            for ((count, version) in versions.withIndex()) {
                host.comes(version)
                delay(Random.nextLong(12))
                if (count % 5 == 0) host.goes()
            }
            pages.cancelAndJoin()
            host.goes()
            ui.latest.first { it == Latest.Unknown }
            val last = versions.last()
            host.comes(last)
            withTimeout(10.seconds) { ui.latest.first { it == Latest.Whole } }
            ui.open()?.use { it.assertAllOf(last) }
            assertTrue("$read files were read", read.get() > 100)
            following.cancelAndJoin()
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.IO,
        does: suspend CoroutineScope.(HostUi) -> Unit,
    ) = runBlocking(threads) {
        does(MadeUpFiles().inside(temporary.root, threads).of(MadeUpFiles.host(StartedApp.HOST)))
    }

    private suspend fun showPages(ui: HostUi) =
        coroutineScope {
            while (isActive) {
                ui.open()?.use { page -> show(page) }
                delay(1)
            }
        }

    /** It is closed at any moment, also while it waits for a file. */
    private suspend fun CoroutineScope.show(page: OpenPage) {
        val shown = versions.single { it.fingerprint == page.ui }
        val closing =
            launch {
                delay(Random.nextLong(100))
                page.close()
            }
        for ((name, bytes) in shown.files) {
            val text = page.text("/$name") ?: continue
            assertEquals(name, String(bytes), text)
            read.incrementAndGet()
        }
        closing.cancelAndJoin()
    }

    private companion object {
        const val CHANGES = 200
    }
}
