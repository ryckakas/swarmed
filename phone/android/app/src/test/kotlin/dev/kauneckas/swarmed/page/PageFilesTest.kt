package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Entry
import dev.kauneckas.swarmed.hosts.HostFiles
import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.File
import java.io.IOException
import java.nio.file.Files

/** What is on the disk, whatever broke off, failed or vanished there, and what goes from it. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageFilesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private lateinit var folder: File
    private val one = MadeUpUi("one")
    private val two = MadeUpUi("two")
    private val hostFolder get() = File(folder, sha256(StartedApp.HOST.bytes()))

    @Before
    fun setUp() {
        folder = File(temporary.root, "pages")
    }

    private fun TestScope.start(folder: File = this@PageFilesTest.folder) = StartedApp(this, folder)

    private fun of(ui: MadeUpUi) = File(hostFolder, ui.fingerprint)

    private fun MadeUpUi.fileOf(name: String) = File(of(this), sha256(name.toByteArray()))

    /** Has all of [ui] on the disk, as an earlier start of the app left it. */
    private fun TestScope.keeps(ui: MadeUpUi): ScriptedUiHost {
        val host = ScriptedUiHost(ui).apply { comes() }
        start().follows(host).cancel()
        runCurrent()
        host.askedSince()
        return host
    }

    private fun said(): List<String> =
        ShadowLog.getLogsForTag("Swarmed").onEach { assertNull(it.throwable) }.map { it.msg }

    /** The folder as it is at each ask of the first visit, which is between any two of its writes. */
    private fun TestScope.everyMoment(ui: MadeUpUi): List<File> {
        val moments = mutableListOf<File>()
        val keep = {
            val moment = File(temporary.root, "moment-${moments.size}")
            if (folder.exists()) folder.copyRecursively(moment) else moment.mkdirs()
            moments += moment
        }
        val host = ScriptedUiHost(ui).apply { comes() }
        host.instead = {
            keep()
            null
        }
        start().follows(host).cancel()
        runCurrent()
        return moments.also { keep() }
    }

    /** As the app may be killed at any moment, also halfway through a file. */
    @Test
    fun `an app that was killed between any two writes never shows half a version`() =
        runTest {
            val moments = everyMoment(one)
            val names = one.files.keys.map { sha256(it.toByteArray()) } + "whole"
            for ((count, moment) in moments.withIndex()) {
                val version = File(moment, of(one).relativeTo(folder).path).apply { mkdirs() }
                for (name in names) File(version, "$name.new").writeText("1\nhalf of")
                val app = start(moment)
                assertEquals(
                    "only the last write makes it whole",
                    count == moments.lastIndex,
                    app.ui.opens.value,
                )
                app.ui.open()?.assertAllOf(one)
                assertEquals(
                    emptyList<File>(),
                    moment.walk().filter { it.name.endsWith(".new") }.toList(),
                )

                val host = ScriptedUiHost(one).apply { comes() }
                app.follows(host)
                assertEquals(Latest.Whole, app.ui.latest.value)
                app.opens().assertAllOf(one)
                val here = (count - 4).coerceIn(0, one.listed.size)
                val asks = if (count == moments.lastIndex) 0 else 5 + one.listed.size - here
                assertEquals("what was here is not fetched again", asks, host.asked.size)
            }
            assertEquals(4 + one.listed.size + 2, moments.size)
        }

    /** A phone that loses its power may forget what it was never told to keep. */
    @Test
    fun `a file that was cut short is not there, and its version is not whole`() =
        runTest {
            val host = keeps(one)
            val file = one.fileOf("font.woff2")
            val whole = file.readBytes()
            for (length in 0 until whole.size) {
                file.writeBytes(whole.copyOf(length))
                assertNull(KeptFile.open(file))
                assertNull(KeptFile.look(file))
            }
            for (bytes in listOf(
                whole + 1,
                ByteArray(0),
                ByteArray(100) { -1 },
                ByteArray(100) { 1 },
            )) {
                file.writeBytes(bytes)
                val app = start()
                assertFalse(app.ui.opens.value)
                app.follows(host).cancel()
                runCurrent()
                assertEquals(1, host.askedSince().count { it == "/font.woff2" })
                app.opens().assertAllOf(one)
            }
        }

    @Test
    fun `a mark that cannot be read says nothing`() =
        runTest {
            val host = keeps(one)
            val mark = File(of(one), "whole")
            val whole = mark.readText()
            for (text in listOf("", "1", "1\n${two.list}", "x\n${one.list}", whole.dropLast(1))) {
                mark.writeText(text)
                assertFalse(text, start().ui.opens.value)
            }
            start().follows(host)
            assertEquals("all is here but the mark", 5, host.asked.size)
            assertTrue(start().ui.opens.value)
        }

    @Test
    fun `a write that fails leaves the file that was there and nothing beside it`() {
        folder.mkdirs()
        val file = File(folder, "a").apply { writeText("old") }
        val written =
            putInPlace(file) {
                it.write(ByteArray(100_000))
                throw IOException("secret words")
            }
        assertFalse(written)
        assertEquals("old", file.readText())
        assertEquals(listOf("a"), folder.list().orEmpty().toList())
        assertEquals(listOf("A file of the UI could not be written: IOException"), said())
    }

    /** What a write meets is the same as with a full disk. */
    @Test
    fun `a phone that cannot write says so, and tries again when it is asked to`() =
        runTest {
            folder.writeText("in the way")
            val host = ScriptedUiHost(one).apply { comes() }
            val app = start()
            app.follows(host)
            assertEquals(Latest.NotKept, app.ui.latest.value)
            assertFalse(app.ui.opens.value)
            assertNull(app.ui.open())
            folder.delete()
            app.ui.tryAgain()
            runCurrent()
            assertEquals(Latest.Whole, app.ui.latest.value)

            of(two).writeText("in the way")
            host.comes(two)
            runCurrent()
            assertEquals(Latest.NotKept, app.ui.latest.value)
            app.opens().assertAllOf(one)
        }

    @Test
    fun `a disk that is full only at the end leaves the version half`() =
        runTest {
            val inTheWay = File(of(one), "whole.new/x").apply { mkdirs() }
            val host = ScriptedUiHost(one)
            val app = start()
            // Clearing away at the start cannot delete a folder that has something in it.
            app.follows(host.apply { comes() })
            assertEquals(Latest.NotKept, app.ui.latest.value)
            assertFalse(app.ui.opens.value)
            inTheWay.parentFile?.deleteRecursively()
            app.ui.tryAgain()
            runCurrent()
            assertEquals(Latest.Whole, app.ui.latest.value)
        }

    @Test
    fun `a file that vanished is none for the page, and is fetched again`() =
        runTest {
            val host = keeps(one)
            val app = start()
            app.follows(host)
            val page = app.opens()
            assertTrue(one.fileOf("font.woff2").delete())
            assertNull(page.file("/font.woff2"))
            runCurrent()
            assertEquals(1, host.asked.count { it == "/font.woff2" })
            assertEquals(Latest.Whole, app.ui.latest.value)
            page.assertAllOf(one)
        }

    @Test
    fun `without a link a file that vanished is none either`() =
        runTest {
            keeps(one)
            val app = start()
            val page = app.opens()
            of(one).deleteRecursively()
            assertNull(page.file("/"))
            assertFalse("the version is not whole any more", app.ui.opens.value)
            assertNull(page.file("/font.woff2"))
        }

    @Test
    fun `a folder that cannot be read has nothing for a page`() =
        runTest {
            keeps(one)
            for (locked in listOf(folder, hostFolder, of(one))) {
                locked.setReadable(false)
                locked.setExecutable(false)
                val app = start()
                locked.setExecutable(true)
                locked.setReadable(true)
                assertFalse(app.ui.opens.value)
            }
            assertTrue(start().ui.opens.value)
        }

    @Test
    fun `a deletion that broke off leaves no version that passes for whole`() =
        runTest {
            keeps(one)
            // A folder with something in it cannot be deleted as if it was the mark, so all of the
            // others are still there when the deletion comes to it.
            assertTrue(File(of(one), "whole").delete())
            assertFalse(start().ui.opens.value)
            VersionFolder(of(one)).delete()
            assertFalse(of(one).exists())
        }

    @Test
    fun `a start clears away all versions but the newest`() =
        runTest {
            keeps(one)
            val old = File(temporary.root, "old").also { of(one).copyRecursively(it) }
            keeps(two)
            assertEquals(listOf(two.fingerprint), hostFolder.list().orEmpty().toList())
            // As if the app was killed before it could delete the older one.
            old.copyRecursively(of(one))
            val app = start()
            assertEquals(listOf(two.fingerprint), hostFolder.list().orEmpty().toList())
            app.opens().assertAllOf(two)
        }

    @Test
    fun `each host has a folder of its own, and those of the others go`() =
        runTest {
            val app = start()
            val other = HostId(ByteArray(32) { 9 })
            assertSame(app.ui, app.files.of(MadeUpFiles.host(StartedApp.HOST)))
            assertNotSame(app.ui, app.files.of(MadeUpFiles.host(other)))
            keeps(one)
            val strange =
                File(
                    folder,
                    sha256(other.bytes()),
                ).also { hostFolder.copyRecursively(it) }
            app.files.keepOnly(setOf(hostFolder.name, PageFiles.nameOf(other)))
            assertTrue(strange.exists())
            app.files.keepOnly(setOf(hostFolder.name))
            assertEquals(listOf(hostFolder.name), folder.list().orEmpty().toList())
            start().opens().assertAllOf(one)
            app.files.keepOnly(emptySet())
            assertEquals(emptyList<String>(), folder.list().orEmpty().toList())
            app.files.keepOnly(emptySet())
        }

    @Test
    fun `a host's folder has the name that its file has in package hosts`() =
        runTest {
            keeps(one)
            val name = PageFiles.nameOf(StartedApp.HOST)
            assertEquals(listOf(name), folder.list().orEmpty().toList())
            val hosts = File(temporary.root, "hosts")
            val asked =
                Entry
                    .of(
                        StartedApp.HOST,
                    ).asked(ByteArray(1), listOf("https://a.example"), 1)
            HostFiles(hosts).write(asked)
            assertEquals(
                name,
                hosts
                    .listFiles()
                    .orEmpty()
                    .single()
                    .nameWithoutExtension,
            )
        }

    @Test
    fun `nothing outside of the folder is ever deleted`() =
        runTest {
            keeps(one)
            val outside = File(temporary.root, "hosts").apply { mkdirs() }
            val host = File(outside, "host.json").apply { writeText("a host") }
            Files.createSymbolicLink(File(folder, "link").toPath(), outside.toPath())
            Files.createSymbolicLink(File(of(one), "link").toPath(), outside.toPath())
            start().files.keepOnly(emptySet())
            assertEquals(emptyList<String>(), folder.list().orEmpty().toList())
            assertEquals("a host", host.readText())
        }

    @Test
    fun `neither a path, a text nor the log says which host, version or file it is`() =
        runTest {
            val host = keeps(one)
            val app = start()
            app.follows(host)
            val page = app.opens()
            one.fileOf("font.woff2").writeText("half")
            page.file("/font.woff2")
            File(of(one), "whole").writeText("half")
            of(two).writeText("in the way")
            host.comes(two)
            runCurrent()
            val id = StartedApp.HOST.bytes().joinToString("") { "%02x".format(it) }
            val texts = said() + listOf(page, page.file("/"), app.ui, app.files).map { "$it" }
            assertTrue("${said()}", said().size > 1)
            for (secret in listOf(
                id,
                hostFolder.name,
                one.fingerprint,
                two.fingerprint,
                "font",
                "/",
            )) {
                for (text in texts) assertFalse(text, secret in text)
            }
            assertFalse(folder.walk().any { id in it.path || "font" in it.path })
        }
}
