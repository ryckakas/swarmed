package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** The look that the phone keeps for each host: when it is there, and when nothing is left of it. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class KeptLookTest : StartsUi() {
    private val dark = look("dark, with roses", "#1a1420")
    private val light = look("light", "#ffffff")
    private val hostFolder get() = File(temporary.root, PageFiles.nameOf(StartedApp.HOST))
    private val file get() = File(hostFolder, "look")

    private fun look(
        text: String,
        background: String? = null,
    ) = checkNotNull(PageLook.of(text, background))

    /** What the next start of the app finds. */
    private fun TestScope.found(): Pair<String, String?>? =
        start()
            .ui.look.now.value
            ?.let { it.text to it.background }

    /** The app with a page of its host on the phone, and so with a folder for that. */
    private fun withPage(does: suspend TestScope.(StartedApp) -> Unit) =
        started { app ->
            app.follows(ScriptedUiHost(one).apply { comes() })
            does(app)
        }

    @Test
    fun `the last one is there at the next start, before there can be a page`() =
        withPage { app ->
            assertNull(app.ui.look.now.value)
            app.ui.look.keep(dark)
            assertTrue("at once for the next page", dark.isSameAs(app.ui.look.now.value))
            app.ui.look.keep(light)
            runCurrent()
            assertEquals("light" to "#ffffff", found())
            app.ui.look.keep(look("no colour"))
            runCurrent()
            assertEquals("no colour" to null, found())

            val next = MadeUpFiles().inside(temporary.root, StandardTestDispatcher(testScheduler))
            val ui = next.of(MadeUpFiles.host(StartedApp.HOST))
            var atFirst: String? = null
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
                ui.opens.first { it }
                atFirst =
                    ui.look.now.value
                        ?.text
            }
            runCurrent()
            assertEquals("no colour", atFirst)
        }

    @Test
    fun `any text comes back as it was, up to the longest`() =
        withPage { app ->
            val awkward = """🌹 ä " \ </script>""" + "\u0000\n"
            for (text in listOf("", awkward, """"\""".repeat(PageLook.LONGEST / 2))) {
                app.ui.look.keep(look(text))
                runCurrent()
                assertEquals(text to null, found())
            }
        }

    @Test
    fun `the same look is not written again`() =
        withPage { app ->
            app.ui.look.keep(dark)
            runCurrent()
            assertTrue(file.delete())
            app.ui.look.keep(look(dark.text, dark.background))
            runCurrent()
            assertFalse(file.exists())
            app.ui.look.keep(light)
            runCurrent()
            assertTrue(file.exists())
        }

    @Test
    fun `it lies in the folder of its host and passes for no version of the page`() =
        withPage { app ->
            app.ui.look.keep(dark)
            runCurrent()
            assertEquals(setOf(one.fingerprint, "look"), versions())
            val next = start()
            next.opens().assertAllOf(one)
            assertEquals(
                "a start clears it away as little",
                setOf(one.fingerprint, "look"),
                versions(),
            )
            assertNull(
                next.files
                    .of(MadeUpFiles.host(HostId(ByteArray(32) { 9 })))
                    .look.now.value,
            )
        }

    @Test
    fun `a half of it is none, and so is anything else that lies there`() =
        withPage { app ->
            app.ui.look.keep(dark)
            runCurrent()
            val whole = file.readText()
            for (length in whole.indices) {
                file.writeText(whole.take(length))
                assertNull(found())
            }
            for (other in listOf("null", "[]", "{}", """{"background":"#1a1420"}""", "\u0000")) {
                file.writeText(other)
                assertNull(other, found())
            }
            file.writeText("""{"text":"${"a".repeat(PageLook.LONGEST + 1)}"}""")
            assertNull(found())
            file.writeText("""{"later":[1],"background":"red","text":"dark"}""")
            assertEquals("dark" to null, found())
            assertTrue(file.delete() && file.mkdirs())
            assertNull(found())
        }

    @Test
    fun `one that cannot be written is there until the app ends, and is tried again`() =
        withPage { app ->
            val inTheWay = File(hostFolder, "look.new/x").apply { mkdirs() }
            app.ui.look.keep(dark)
            runCurrent()
            assertFalse(file.exists())
            assertEquals(
                dark.text,
                app.ui.look.now.value
                    ?.text,
            )
            inTheWay.parentFile?.deleteRecursively()
            app.ui.look.keep(dark)
            runCurrent()
            assertEquals(dark.text to dark.background, found())
        }

    @Test
    fun `one that is forgotten is gone from the disk too, and another is kept as ever`() =
        withPage { app ->
            app.ui.look.keep(dark)
            runCurrent()
            app.ui.look.forget()
            assertNull(app.ui.look.now.value)
            assertFalse(file.exists())
            assertNull(found())
            app.ui.look.forget()
            app.ui.look.keep(dark)
            runCurrent()
            assertEquals("the same one too", dark.text to dark.background, found())
        }

    @Test
    fun `one that is forgotten before the disk had it never gets there`() =
        withPage { app ->
            app.ui.look.keep(dark)
            app.ui.look.forget()
            runCurrent()
            assertFalse(file.exists())
            assertNull(found())
        }

    @Test
    fun `without the folder of its host nothing is written, and none is made`() =
        started { app ->
            app.ui.look.keep(dark)
            runCurrent()
            assertFalse(hostFolder.exists())
        }

    /** The page of a host that is gone may still have been there as that went. */
    @Test
    fun `a host that is gone has none, whatever its page says after that, also once it is back`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            val gone = app.ui
            app.follows(host).cancel()
            gone.look.keep(dark)
            runCurrent()
            assertTrue(file.exists())
            app.files.keepOnly(emptySet())
            assertFalse(hostFolder.exists())
            gone.look.keep(light)
            runCurrent()
            assertFalse(hostFolder.exists())

            val back = app.files.of(MadeUpFiles.host(StartedApp.HOST))
            assertNotSame(gone, back)
            backgroundScope.launch { back.follow(host.link, host) }
            runCurrent()
            assertTrue("it has a folder of the same name", hostFolder.isDirectory)
            gone.look.keep(dark)
            gone.look.keep(light)
            runCurrent()
            assertFalse(file.exists())
            assertNull(back.look.now.value)
            assertNull(found())
            back.look.keep(dark)
            runCurrent()
            gone.look.forget()
            assertEquals(dark.text to dark.background, found())
        }

    @Test
    fun `a host that stays keeps its look as others go`() =
        withPage { app ->
            app.ui.look.keep(dark)
            app.files.keepOnly(setOf(hostFolder.name))
            app.ui.look.keep(light)
            runCurrent()
            assertEquals(light.text to light.background, found())
        }

    /** Real threads, since a write that is under way has to end before the folder is deleted. */
    @Test
    fun `letting go waits for the write that is under way, and none comes after it`() =
        onThreads { threads ->
            val folder = temporary.newFolder("host")
            repeat(TRIES) { number ->
                folder.mkdirs()
                val job = Job()
                val look = KeptLook(File(folder, "look"), CoroutineScope(job + threads))
                val begun = CountDownLatch(1)
                val says =
                    thread {
                        repeat(SAYS) {
                            look.keep(look("$number $it"))
                            begun.countDown()
                        }
                    }
                assertTrue(begun.await(10, TimeUnit.SECONDS))
                look.letGo()
                deleteAll(folder)
                folder.mkdirs()
                says.join()
                job.children.toList().joinAll()
                assertEquals(emptyList<String>(), folder.list().orEmpty().toList())
            }
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.IO,
        does: suspend (CoroutineDispatcher) -> Unit,
    ) = runTest { does(threads) }

    @Test
    fun `nothing of it is in the log`() =
        withPage { app ->
            File(hostFolder, "look.new/x").mkdirs()
            app.ui.look.keep(dark)
            runCurrent()
            file.writeText("""{"text":"dark, with roses"""")
            assertNull(found())
            val said = ShadowLog.getLogsForTag("Swarmed").map { "${it.msg} ${it.throwable}" }
            assertEquals(said.toString(), 2, said.size)
            for (text in said) assertFalse(text, "roses" in text || hostFolder.name in text)
        }

    private companion object {
        const val TRIES = 50
        const val SAYS = 20
    }
}
