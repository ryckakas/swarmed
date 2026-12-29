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
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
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
import kotlin.time.Duration.Companion.days

/** What was typed and not sent: when it is there again, and each way in which it goes. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class KeptDraftsTest : StartsUi() {
    private val made = MadeUpFiles()
    private val hostFolder get() = File(temporary.root, PageFiles.nameOf(StartedApp.HOST))
    private val kept get() =
        hostFolder.listFiles().orEmpty().filter { it.name.startsWith("drafts-") }

    /** The app from one start to the next, with a page of its host that has said hello. */
    private inner class App(
        test: TestScope,
        profile: String,
        disk: CoroutineDispatcher,
    ) {
        val files = made.inside(temporary.root, disk)
        val ui = files.of(MadeUpFiles.host(StartedApp.HOST, profile))
        val drafts = ui.drafts

        init {
            hostFolder.mkdirs()
            test.runCurrent()
        }

        val page = drafts.meets()

        /** What the page was given, by its place. */
        val given get() = page.given.associate { it.place to it.text }
        val isLost get() = drafts.disk.isLost.value
        val keeps get() = drafts.disk.keeps.value
    }

    private fun TestScope.starts(
        profile: String = "a profile",
        disk: CoroutineDispatcher = StandardTestDispatcher(testScheduler),
    ) = App(this, profile, disk)

    private fun with(does: suspend TestScope.(App) -> Unit) = runTest { does(starts()) }

    /** What the next start of the app finds. */
    private fun TestScope.found(): Map<String, String> = starts().given

    /** The page says this, and all that comes of it at once is done. */
    private fun TestScope.says(
        app: App,
        place: String,
        text: String?,
    ) {
        app.page.has(place, text)
        runCurrent()
    }

    /** The next page, which takes care of what is typed. */
    private fun takesOver(app: App): KeptDrafts.Hand {
        val next = app.drafts.meets()
        next.takesOver()
        return next
    }

    /** The disk takes nothing new from now on, but deletes what it is told to. */
    private fun fills() {
        val file = File(hostFolder, "drafts-${sha256("a profile".toByteArray())}.new/x")
        assertTrue(file.mkdirs())
    }

    private fun isFreeAgain() = kept.filter { it.isDirectory }.forEach(::deleteAll)

    @Test
    fun `what was typed is there at the next start, before there can be a page`() =
        started { first ->
            first.follows(ScriptedUiHost(one).apply { comes() })
            val app = starts()
            assertEquals("nothing at first", emptyMap<String, String>(), app.given)
            says(app, MESSAGE, "Please water the roses 🌹")
            says(app, NEW, "Plant a hedge")
            assertEquals(
                mapOf(MESSAGE to "Please water the roses 🌹", NEW to "Plant a hedge"),
                found(),
            )

            val ui =
                made
                    .inside(temporary.root, StandardTestDispatcher(testScheduler))
                    .of(MadeUpFiles.host(StartedApp.HOST))
            var atFirst: List<String>? = null
            backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
                ui.opens.first { it }
                atFirst =
                    ui.drafts
                        .meets()
                        .given
                        .map { it.place }
            }
            runCurrent()
            assertEquals(listOf(MESSAGE, NEW), atFirst)
        }

    @Test
    fun `any text and any place comes back as it was, up to the longest`() =
        with { app ->
            val awkward = """🌹 ä " \ </script>""" + "\u0000\n"
            val longest = """"\""".repeat(131_072)
            for ((place, text) in listOf(
                awkward to "",
                MESSAGE to awkward,
                "p".repeat(1_024) to longest,
            )) {
                says(app, place, text)
                assertEquals(text, found()[place])
            }
        }

    @Test
    fun `the last of what a page says of a place counts, and the others stay`() =
        with { app ->
            says(app, NEW, "Plant a hedge")
            for (text in listOf("P", "Pl", "Please")) says(app, MESSAGE, text)
            assertEquals(mapOf(NEW to "Plant a hedge", MESSAGE to "Please"), found())
        }

    @Test
    fun `what is sent or cleared goes at once, and the file with the last`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            says(app, MESSAGE, "Please")
            says(app, NEW, "Plant a hedge")
            says(app, MESSAGE, null)
            assertEquals(mapOf(NEW to "Plant a hedge"), found())
            assertEquals(1, kept.size)
            says(app, NEW, null)
            assertEquals(emptyList<File>(), kept)
            assertEquals(emptyMap<String, String>(), found())
        }

    @Test
    fun `the disk shows that there is something and about how much, and nothing else of it`() =
        with { app ->
            says(app, MESSAGE, "Please water the roses")
            val file = kept.single()
            assertEquals("drafts-${sha256("a profile".toByteArray())}", file.name)
            val held = file.readText(Charsets.ISO_8859_1)
            for (word in listOf(MESSAGE, "roses", "place", "format")) assertFalse(word in held)
            assertEquals("in full 4 KB", listOf(4_096), made.safe.lengths)
            says(app, MESSAGE, "a".repeat(4_096))
            assertEquals(8_192, made.safe.lengths.last())
        }

    /** The safe would open it, as it is bound to the host alone. */
    @Test
    fun `what is there of another pairing is deleted unread, and nothing is said`() =
        with { app ->
            says(app, MESSAGE, "Please")
            val before = kept.single()
            val opened = made.safe.opened
            val anew = starts("another profile")
            assertEquals(emptyMap<String, String>(), anew.given)
            assertFalse(anew.isLost)
            assertFalse(before.exists())
            says(anew, MESSAGE, "Another")
            assertNotEquals(before.name, kept.single().name)
            assertEquals(opened, made.safe.opened)
        }

    @Test
    fun `it cannot pass for that of another pairing or another host`() =
        with { app ->
            says(app, MESSAGE, "Please")
            val bytes = kept.single().readBytes()
            val name = "drafts-${sha256("another profile".toByteArray())}"
            File(hostFolder, name).writeBytes(bytes)
            assertTrue(starts("another profile").isLost)

            val other = HostId(ByteArray(32) { 9 })
            val others = File(temporary.root, PageFiles.nameOf(other)).apply { mkdirs() }
            File(others, "drafts-${sha256("a profile".toByteArray())}").writeBytes(bytes)
            val drafts = starts().files.of(MadeUpFiles.host(other)).drafts
            runCurrent()
            assertTrue(drafts.disk.isLost.value)
            assertEquals(emptyList<Draft>(), drafts.meets().given)
        }

    @Test
    fun `only the page that said hello last is listened to`() =
        with { app ->
            says(app, MESSAGE, "Please")
            app.page.takesOver()
            assertTrue(app.drafts.isInHand)
            val next = app.drafts.meets()
            assertEquals(listOf("Please"), next.given.map { it.text })
            assertFalse("it has not said so yet", app.drafts.isInHand)
            app.page.takesOver()
            says(app, MESSAGE, null)
            says(app, NEW, "Late")
            assertFalse(app.drafts.isInHand)
            assertEquals(mapOf(MESSAGE to "Please"), found())
            next.has(MESSAGE, null)
            runCurrent()
            assertEquals(emptyMap<String, String>(), found())
        }

    @Test
    fun `after a page that was never seen the next one is given nothing, and the file stays`() =
        with { app ->
            says(app, MESSAGE, "Please")
            app.drafts.withholds()
            val next = app.drafts.meets()
            assertEquals(emptyList<Draft>(), next.given)
            assertEquals(1, kept.size)
            next.has(NEW, "Plant a hedge")
            runCurrent()
            val both = mapOf(MESSAGE to "Please", NEW to "Plant a hedge")
            assertEquals(
                both,
                app.drafts
                    .meets()
                    .given
                    .associate { it.place to it.text },
            )
            assertEquals(both, found())
        }

    /** Only a page that takes care of what is typed would show it. */
    @Test
    fun `that something is held back is known once the page would show it, as long as it is`() =
        with { app ->
            app.page.takesOver()
            app.drafts.withholds()
            takesOver(app)
            assertFalse("nothing is kept", app.drafts.onPage.isHeldBack.value)

            val page = takesOver(app)
            for (place in listOf(MESSAGE, NEW, "3", "4")) page.has(place, "Please")
            assertFalse("it was typed there", app.drafts.onPage.isHeldBack.value)
            app.drafts.withholds()
            assertFalse("the page still has it", app.drafts.onPage.isHeldBack.value)
            val next = app.drafts.meets()
            assertFalse(app.drafts.onPage.isHeldBack.value)
            next.takesOver()
            next.has("5", "Please")
            // Another text, the same one, none, and one that is not kept.
            next.has(MESSAGE, "Please water")
            next.has(NEW, "Please")
            next.has("3", null)
            assertTrue("one is left", app.drafts.onPage.isHeldBack.value)
            next.has("4", "a".repeat(262_145))
            assertFalse(app.drafts.onPage.isHeldBack.value)

            app.drafts.withholds()
            takesOver(app)
            assertTrue(app.drafts.onPage.isHeldBack.value)
            val last = app.drafts.meets()
            assertEquals(3, last.given.size)
            assertFalse("the next page has it", app.drafts.onPage.isHeldBack.value)
        }

    @Test
    fun `once the user knows it, or it is gone, nothing is held back`() =
        with { app ->
            says(app, MESSAGE, "Please")

            fun holds(): KeptDrafts.Hand {
                app.drafts.withholds()
                return takesOver(app)
            }
            val misses = { holds().missed() }
            val ends = listOf(app.drafts.onPage::knowsHeldBack, misses, app.drafts::letGo)
            for (end in ends) {
                val page = holds()
                assertTrue(app.drafts.onPage.isHeldBack.value)
                end()
                page.takesOver()
                assertFalse(app.drafts.onPage.isHeldBack.value)
                app.drafts.meets().has(MESSAGE, "Please")
                runCurrent()
            }
        }

    @Test
    fun `what is too long or too much leaves nothing at its place, and the rest as it was`() =
        with { app ->
            val longest = "a".repeat(262_144)
            says(app, MESSAGE, "Please")
            says(app, NEW, "Plant a hedge")
            says(app, MESSAGE, longest + "a")
            assertEquals("no older text either", mapOf(NEW to "Plant a hedge"), found())
            says(app, "p".repeat(1_025), "Please")
            assertEquals(1, found().size)
            says(app, NEW, null)

            for (number in 1..4) says(app, "$number", longest)
            assertEquals(4, found().size)
            says(app, "5", "a")
            assertEquals("more than all together have", 4, found().size)
            says(app, "4", longest.drop(1))
            says(app, "5", "a")
            assertEquals(5, found().size)
            for (number in 1..5) says(app, "$number", null)

            for (number in 1..201) says(app, "$number", "a")
            assertEquals((1..200).map { "$it" }.toSet(), found().keys)
            says(app, "200", "b")
            assertEquals("b", found()["200"])
        }

    @Test
    fun `while somebody types the first change is written at once, and then the last every 2 s`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            val written = made.safe.lengths
            says(app, MESSAGE, "0")
            assertEquals(1, written.size)
            for (tenth in 1..100) {
                advances(100)
                says(app, MESSAGE, "$tenth")
                assertEquals("after $tenth tenths", 1 + tenth / 20, written.size)
            }
            // Its 2 s were over right before the hundredth came.
            assertEquals("99", found()[MESSAGE])
            says(app, MESSAGE, "the last")
            assertEquals("99", found()[MESSAGE])
            advances(2_000)
            assertEquals("the last", found()[MESSAGE])
            advances(60_000)
            assertEquals("and no more than that", 7, written.size)
            says(app, MESSAGE, "after a while")
            assertEquals("at once again", "after a while", found()[MESSAGE])
        }

    @Test
    fun `whatever was written at once, the next change waits for its 2 s`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            says(app, NEW, "Plant a hedge")
            advances(1_500)
            says(app, NEW, null)
            says(app, MESSAGE, "P")
            assertEquals("gone at once", emptyMap<String, String>(), found())
            advances(1_900)
            assertEquals(emptyMap<String, String>(), found())
            advances(100)
            assertEquals(mapOf(MESSAGE to "P"), found())
        }

    @Test
    fun `before another app is opened and as the page goes out of use the last word is written`() =
        with { app ->
            val moments =
                listOf(app.drafts::writesNow, { app.drafts.isInUse(typing = false) })
            for ((number, moment) in moments.withIndex()) {
                app.drafts.isInUse(typing = true)
                says(app, MESSAGE, "a$number")
                says(app, MESSAGE, "b$number")
                assertEquals("a$number", found()[MESSAGE])
                moment()
                runCurrent()
                assertEquals("b$number", found()[MESSAGE])
                advances(2_000)
            }
        }

    @Test
    fun `while the page is not in use each change is written at once`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            app.drafts.isInUse(typing = false)
            for (number in 1..5) {
                says(app, MESSAGE, "$number")
                assertEquals("$number", found()[MESSAGE])
            }
        }

    @Test
    fun `the same text again is no change`() =
        with { app ->
            says(app, MESSAGE, "Please")
            made.now += 1.days.inWholeMilliseconds
            says(app, MESSAGE, "Please")
            says(app, NEW, null)
            assertEquals(1, made.safe.lengths.size)
        }

    @Test
    fun `a disk that takes nothing more keeps the last file, which is only older`() =
        with { app ->
            says(app, NEW, "Plant a hedge")
            says(app, MESSAGE, "Please")
            fills()
            says(app, MESSAGE, "Please water")
            assertEquals(DraftsDisk.Keeps.No, app.keeps)
            isFreeAgain()
            assertEquals(mapOf(NEW to "Plant a hedge", MESSAGE to "Please"), found())
            assertEquals("until the next change", DraftsDisk.Keeps.No, app.keeps)
            says(app, MESSAGE, "Please water the roses")
            assertEquals(DraftsDisk.Keeps.Yes, app.keeps)
            assertEquals("Please water the roses", found()[MESSAGE])
        }

    @Test
    fun `a disk that takes nothing more never keeps what is gone`() =
        with { app ->
            for (next in listOf(null, "Another")) {
                says(app, NEW, "Plant a hedge")
                says(app, MESSAGE, "Please")
                fills()
                // The second time it is another text by the time that the disk is asked.
                app.page.has(MESSAGE, null)
                says(app, MESSAGE, next)
                isFreeAgain()
                assertEquals(emptyList<File>(), kept)
                assertEquals(DraftsDisk.Keeps.No, app.keeps)
                says(app, MESSAGE, "Once more")
                assertEquals(mapOf(NEW to "Plant a hedge", MESSAGE to "Once more"), found())
                assertEquals(DraftsDisk.Keeps.Yes, app.keeps)
            }
        }

    /** It goes by the file, and not by what it tried to write last. */
    @Test
    fun `what never came to the disk takes nothing with it as it goes`() =
        with { app ->
            says(app, NEW, "Plant a hedge")
            fills()
            says(app, MESSAGE, "Please")
            says(app, MESSAGE, null)
            isFreeAgain()
            assertEquals(mapOf(NEW to "Plant a hedge"), found())
        }

    @Test
    fun `a file that is in the way once is written at the second try`() =
        with { app ->
            says(app, MESSAGE, "Please")
            says(app, NEW, "Plant a hedge")
            var fails = true
            made.safe.before = {
                made.safe.seals = !fails
                fails = false
            }
            says(app, MESSAGE, null)
            assertEquals(mapOf(NEW to "Plant a hedge"), found())
            assertEquals(DraftsDisk.Keeps.Yes, app.keeps)
        }

    @Test
    fun `once the user knows that nothing is kept it is said again only after it was`() =
        with { app ->
            fills()
            says(app, MESSAGE, "a")
            assertEquals(DraftsDisk.Keeps.No, app.keeps)
            app.drafts.disk.knowsNotKept()
            says(app, MESSAGE, "b")
            says(app, MESSAGE, null)
            says(app, MESSAGE, "c")
            assertEquals(DraftsDisk.Keeps.NoAsKnown, app.keeps)
            isFreeAgain()
            says(app, MESSAGE, "d")
            assertEquals(DraftsDisk.Keeps.Yes, app.keeps)
            fills()
            says(app, MESSAGE, "e")
            assertEquals(DraftsDisk.Keeps.No, app.keeps)
        }

    @Test
    fun `what cannot be read is said to be lost, and is there again if that was for a moment`() =
        with { app ->
            says(app, MESSAGE, "Please")
            made.safe.opens = false
            repeat(2) {
                val next = starts()
                assertTrue(next.isLost)
                assertEquals(emptyMap<String, String>(), next.given)
                says(next, MESSAGE, null)
                assertEquals("nothing goes by that", 1, kept.size)
            }
            made.safe.opens = true
            val later = starts()
            assertFalse(later.isLost)
            assertEquals(mapOf(MESSAGE to "Please"), later.given)
        }

    @Test
    fun `what is lost goes once the user has read that, or as something new is kept`() =
        with { app ->
            says(app, MESSAGE, "Please")
            made.safe.opens = false
            val told = starts()
            told.drafts.disk.knowsLost()
            assertFalse(told.isLost)
            runCurrent()
            assertEquals(emptyList<File>(), kept)
            assertFalse(starts().isLost)

            says(told, MESSAGE, "Please")
            val types = starts()
            says(types, NEW, "Plant a hedge")
            assertTrue("it is still to be read", types.isLost)
            types.drafts.disk.knowsLost()
            runCurrent()
            made.safe.opens = true
            assertEquals("which takes nothing new away", mapOf(NEW to "Plant a hedge"), found())
        }

    @Test
    fun `a half of it, or what a newer app wrote, is lost and breaks nothing`() =
        with { app ->
            says(app, MESSAGE, "Please")
            val whole = kept.single().readBytes()
            val bound = StartedApp.HOST.bytes() + "a profile".toByteArray()
            for (length in listOf(0, 1, bound.size, bound.size + 9, bound.size + 60)) {
                kept.single().writeBytes(whole.copyOf(length))
                assertTrue("$length", starts().isLost)
            }
            for (text in listOf("""{"format":2,"drafts":[]}""", "[]", "", """{"format":1}""")) {
                kept.single().writeBytes(checkNotNull(made.safe.seal(text.toByteArray(), bound)))
                assertTrue(text, starts().isLost)
            }
            val fields =
                """{"later":1,"format":1,"drafts":[{"changed_at":${made.now},"text":"a","x":[],""" +
                    """"place":"b"}]}"""
            kept.single().writeBytes(checkNotNull(made.safe.seal(fields.toByteArray(), bound)))
            assertEquals(mapOf("b" to "a"), found())
        }

    @Test
    fun `a text goes 90 days after it was changed last, and the others stay`() =
        with { app ->
            says(app, MESSAGE, "Please")
            says(app, NEW, "Plant a hedge")
            made.now += 80.days.inWholeMilliseconds
            assertEquals(2, found().size)
            says(app, MESSAGE, "Please water")
            made.now += 11.days.inWholeMilliseconds
            assertEquals(mapOf(MESSAGE to "Please water"), found())
            made.now -= 11.days.inWholeMilliseconds
            assertEquals("from the disk too", mapOf(MESSAGE to "Please water"), found())
            made.now += 91.days.inWholeMilliseconds
            assertEquals(emptyMap<String, String>(), found())
            assertEquals(emptyList<File>(), kept)
        }

    @Test
    fun `a text of a day that is still to come counts from the start that finds it`() =
        with { app ->
            made.now += 1_000.days.inWholeMilliseconds
            says(app, MESSAGE, "Please")
            made.now -= 1_000.days.inWholeMilliseconds
            assertEquals(1, found().size)
            made.now += 91.days.inWholeMilliseconds
            assertEquals(emptyMap<String, String>(), found())
        }

    @Test
    fun `for a host that is not shown the file's own time counts, and it is not opened`() =
        with { app ->
            says(app, MESSAGE, "Please")
            val file = kept.single()
            made.safe.opens = false

            suspend fun starts(later: Int): Boolean {
                made.now += later.days.inWholeMilliseconds
                made.inside(temporary.root, StandardTestDispatcher(testScheduler)).oldDraftsGo()
                return file.exists()
            }
            assertTrue(starts(later = 89))
            assertFalse(starts(later = 2))

            made.safe.opens = true
            val last = starts()
            says(last, MESSAGE, "Please")
            made.now -= 1_000.days.inWholeMilliseconds
            assertTrue("a day that is still to come", starts(later = 0))
            assertTrue(starts(later = 89))
            assertFalse(starts(later = 2))
        }

    @Test
    fun `without the folder of its host nothing is written, and none is made`() =
        with { app ->
            assertTrue(hostFolder.deleteRecursively())
            says(app, MESSAGE, "Please")
            assertFalse(hostFolder.exists())
            assertEquals(DraftsDisk.Keeps.No, app.keeps)
        }

    /** The page of a host that is gone may still have been there as that went. */
    @Test
    fun `a host that is gone has none, whatever its page says after that, also once it is back`() =
        with { gone ->
            says(gone, MESSAGE, "Please")
            gone.files.forget(StartedApp.HOST)
            assertFalse(hostFolder.exists())
            val back = starts()
            val late = gone.drafts.meets()
            assertEquals(emptyList<Draft>(), late.given)
            for (page in listOf(gone.page, late)) page.has(MESSAGE, "Late")
            gone.drafts.writesNow()
            gone.drafts.settles()
            gone.drafts.disk.knowsLost()
            runCurrent()
            assertEquals(emptyList<File>(), kept)
            says(back, NEW, "Plant a hedge")
            gone.page.has(MESSAGE, null)
            runCurrent()
            assertEquals(mapOf(NEW to "Plant a hedge"), found())
        }

    /** Real threads, since a write that is under way has to end before the folder is deleted. */
    @Test
    fun `letting go waits for the write that is under way, and none comes after it`() =
        onThreads { threads ->
            val folder = temporary.newFolder("host")
            repeat(TRIES) { number ->
                folder.mkdirs()
                val job = Job()
                val scope = CoroutineScope(job + threads)
                val file = DraftsFile(folder, StartedApp.HOST, "a profile", made.safe)
                val drafts = KeptDrafts(DraftsDisk(file, scope), scope, made::now)
                val begun = CountDownLatch(1)
                val page = drafts.meets()
                val says =
                    thread {
                        repeat(SAYS) {
                            page.has(MESSAGE, "$number $it")
                            begun.countDown()
                        }
                    }
                assertTrue(begun.await(10, TimeUnit.SECONDS))
                drafts.letGo()
                deleteAll(folder)
                folder.mkdirs()
                says.join()
                job.children
                    .toList()
                    .onEach { it.cancel() }
                    .joinAll()
                assertEquals(emptyList<String>(), folder.list().orEmpty().toList())
            }
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.IO,
        does: suspend (CoroutineDispatcher) -> Unit,
    ) = runTest { does(threads) }

    @Test
    fun `nothing of it is in the log or in any words`() =
        with { app ->
            fills()
            says(app, MESSAGE, "Please water the roses")
            isFreeAgain()
            says(app, MESSAGE, "Please water the roses now")
            val bound = StartedApp.HOST.bytes() + "a profile".toByteArray()
            val half = """{"format":1,"drafts":[{"place":"$MESSAGE","text":"roses"""
            kept.single().writeBytes(checkNotNull(made.safe.seal(half.toByteArray(), bound)))
            assertTrue(starts().isLost)
            val said = ShadowLog.getLogsForTag("Swarmed").map { "${it.msg} ${it.throwable}" }
            assertEquals(said.toString(), 2, said.size)
            val words =
                listOf(
                    app.drafts.meets(),
                    app.drafts.meets().given,
                    PageSays.Draft(MESSAGE, "roses"),
                    readPage(JSONObject(mapOf("type" to "draft", "place" to MESSAGE)).toString()),
                )
            for (text in said + words.map { "$it" }) {
                for (secret in listOf("roses", MESSAGE, hostFolder.name)) {
                    assertFalse(text, secret in text)
                }
            }
        }

    private fun TestScope.advances(milliseconds: Long) {
        testScheduler.advanceTimeBy(milliseconds)
        runCurrent()
    }

    private companion object {
        const val MESSAGE = "1/message/12"
        const val NEW = "1/new-task/Garden shed"
        const val TRIES = 50
        const val SAYS = 20
    }
}
