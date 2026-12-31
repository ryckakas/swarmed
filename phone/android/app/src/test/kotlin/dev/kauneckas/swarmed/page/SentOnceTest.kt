package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.page.ScriptedPage.Companion.draft
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import kotlin.random.Random
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/**
 * That the disk has what a page said of a text before the press that sends it goes out. Else the next
 * page would take a text for unsent that was sent, and the user would send it twice.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class SentOnceTest : StartsPages() {
    /** One page over a disk that can be held up, and what that had as each press came to the link. */
    private class App(
        private val test: TestScope,
        private val files: StartedApp,
        val bridge: Bridged,
    ) {
        val page = bridge.opens()
        val disk get() = files.disk
        val safe get() = files.made.safe
        val drafts get() = files.ui.drafts
        val typed get() = files.typed
        val found = mutableListOf<Map<String, String>>()
        val arrived get() =
            bridge.link.asked
                .mapNotNull { it.press }

        init {
            bridge.link.answers = { request ->
                if (request.press != null) found += typed
                said("7")
            }
            page.says(ScriptedPage.DRAFTS)
        }

        fun passes(time: Duration) {
            test.advanceTimeBy(time)
            test.runCurrent()
        }

        fun goesOn() {
            disk.goesOn()
            test.runCurrent()
        }
    }

    private fun with(does: suspend TestScope.(App) -> Unit) =
        started { files -> does(App(this, files, bridges(files))) }

    @Test
    fun `a press goes out once the disk has what the page said before it`() =
        with { app ->
            app.page.types(MESSAGE, TEXT)
            assertEquals(mapOf(MESSAGE to TEXT), app.typed)
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1)
            app.passes(4_999.milliseconds)
            assertEquals(emptyList<Any>(), app.arrived)
            assertEquals("", app.page.of(1))
            app.goesOn()
            assertEquals(listOf(mapOf(MESSAGE to SENT)), app.found)
            assertEquals("200 7", app.page.of(1))
        }

    /** A press may be the first thing that a page says after somebody typed. */
    @Test
    fun `it does not wait for the pause between two writes, and the disk has the last word`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            app.page.types(MESSAGE, "P")
            app.page.types(MESSAGE, TEXT)
            app.page.types(OTHER, "Plant a hedge")
            app.page.types(MESSAGE, SENT)
            assertEquals(mapOf(MESSAGE to "P"), app.typed)
            app.page.presses(1)
            assertEquals(listOf(mapOf(MESSAGE to SENT, OTHER to "Plant a hedge")), app.found)
        }

    /** All that is left of a disk that hangs: `DraftsWrites.settles` says what may come of it. */
    @Test
    fun `after 5 seconds it goes out all the same, and the disk gets the mark once it goes on`() =
        with { app ->
            app.page.types(MESSAGE, TEXT)
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1)
            app.passes(5.seconds)
            assertEquals(listOf(PRESS), app.arrived)
            assertEquals("the one gap", listOf(mapOf(MESSAGE to TEXT)), app.found)
            app.goesOn()
            assertEquals(mapOf(MESSAGE to SENT), app.typed)
            assertEquals("it was made once", 1, app.arrived.size)
        }

    @Test
    fun `nothing but a press waits for the disk`() =
        with { app ->
            app.disk.holds()
            app.page.types(MESSAGE, TEXT)
            app.page.reads(1)
            app.page.asks(2, "/api", "GET")
            app.page.asks(3, "/api/press", press = PRESS)
            assertEquals("200 7", app.page.of(1))
            assertEquals("200 7", app.page.of(2))
            assertEquals("""200 {"press":"not_done"}""", app.page.of(3))
        }

    @Test
    fun `a press waits for nothing where the disk has all that was said`() =
        with { app ->
            app.disk.holds()
            app.page.presses(1, press(1))
            assertEquals("nothing was typed yet", 1, app.arrived.size)
            app.goesOn()
            app.page.types(MESSAGE, SENT)
            app.page.presses(2, press(2))
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(3, press(3))
            assertEquals((1..3).map { press(it) }, app.arrived)
        }

    @Test
    fun `where the disk takes nothing there is no text any more as the press comes to the host`() =
        with { app ->
            app.page.types(MESSAGE, TEXT)
            app.page.types(OTHER, "Plant a hedge")
            app.safe.seals = false
            app.page.types(MESSAGE, SENT)
            assertEquals("it only changed", TEXT, app.typed[MESSAGE])
            app.page.presses(1)
            assertEquals(listOf(emptyMap<String, String>()), app.found)
            assertEquals(DraftsDisk.Keeps.No, app.drafts.disk.keeps.value)

            app.safe.seals = true
            app.page.types(MESSAGE, null)
            assertEquals("what is left comes back", mapOf(OTHER to "Plant a hedge"), app.typed)
            assertEquals(DraftsDisk.Keeps.Yes, app.drafts.disk.keeps.value)
        }

    @Test
    fun `presses go out in the order in which they were made`() =
        with { app ->
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1, press(1))
            app.page.presses(2, press(2))
            app.page.types(OTHER, "Plant a hedge")
            app.passes(1.seconds)
            app.page.presses(3, press(3))
            assertEquals(emptyList<Any>(), app.arrived)
            app.goesOn()
            assertEquals((1..3).map { press(it) }, app.arrived)

            app.disk.holds()
            app.page.types(MESSAGE, null)
            app.page.presses(4, press(4))
            app.passes(1.seconds)
            app.page.presses(5, press(5))
            app.passes(10.seconds)
            assertEquals("also those that waited in vain", (1..5).map { press(it) }, app.arrived)
        }

    @Test
    fun `one that has nothing to wait for does not overtake one that waits`() =
        with { app ->
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1, press(1))
            // As the disk has it still.
            app.page.types(MESSAGE, null)
            app.page.presses(2, press(2))
            assertEquals(emptyList<Any>(), app.arrived)
            app.goesOn()
            assertEquals(listOf(press(1), press(2)), app.arrived)
        }

    @Test
    fun `one that waits for the disk goes out though its page is gone by then`() =
        with { app ->
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1)
            app.page.calls.close()
            runCurrent()
            assertEquals(emptyList<Any>(), app.arrived)
            app.goesOn()
            assertEquals(listOf(mapOf(MESSAGE to SENT)), app.found)
        }

    /** Its page was told that nobody knows, and may have heard from the host that it was not done. */
    @Test
    fun `but not over the next link, once its own went while it waited`() =
        with { app ->
            app.disk.holds()
            app.page.types(MESSAGE, SENT)
            app.page.presses(1)
            app.bridge.waits()
            assertEquals("failed", app.page.of(1))
            app.bridge.isBack()
            app.goesOn()
            assertEquals(emptyList<Any>(), app.arrived)
            assertEquals("failed", app.page.of(1))
            assertEquals(mapOf(MESSAGE to SENT), app.typed)
        }

    @Test
    fun `what a page said before the photo chooser opens is written, read or not`() =
        with { app ->
            app.drafts.isInUse(typing = true)
            app.page.types(MESSAGE, "P")
            app.page.calls.hears(draft(MESSAGE, TEXT))
            app.page.calls.keepsNow()
            runCurrent()
            assertEquals(mapOf(MESSAGE to TEXT), app.typed)
            app.page.calls.close()
            app.page.calls.keepsNow()
        }

    /**
     * On real threads, over a disk that is slow and fails every now and then, while somebody types on and
     * the app comes and goes.
     */
    @Test
    fun `whatever the disk does, a text without its mark is never there as its press arrives`() =
        onThreads { threads ->
            val made = MadeUpFiles()
            val host = MadeUpFiles.host(StartedApp.HOST)
            File(temporary.root, PageFiles.nameOf(host.id)).mkdirs()
            val failed = AtomicInteger()
            made.safe.before = { if (!made.safe.isSlowAndWorks()) failed.incrementAndGet() }
            val ui = made.inside(temporary.root, threads).of(host)
            val sending = ConcurrentHashMap<String, Pair<String, String>>()
            val had = ConcurrentHashMap.newKeySet<String>()
            val link = ScriptedLink()
            link.answers = { request ->
                val (place, text) = sending.getValue(checkNotNull(request.press).key)
                had += "${made.typed(temporary.root, host)[place]?.removePrefix(text)}"
                said("7")
            }
            val page = Threads(this@SentOnceTest, ui, link, threads)
            withTimeout(60.seconds) {
                val others = launch { page.isTypedOnAndLeft() }
                List(LANES) { lane ->
                    launch {
                        for (number in 1..SENDS) {
                            val id = lane * SENDS + number
                            val (place, text) = "1/message/$lane" to "text $id"
                            sending[press(id).key] = place to text
                            page.sends(id, place, text)
                        }
                    }
                }.joinAll()
                others.cancel()
            }
            ui.letGo()
            assertEquals(LANES * SENDS, link.asked.size)
            assertTrue("$failed", failed.get() > 10)
            // It had the mark, or nothing at all.
            assertEquals(setOf(MARK, "null"), had)
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.IO,
        does: suspend CoroutineScope.(CoroutineDispatcher) -> Unit,
    ) = runBlocking(threads) { does(threads) }

    /** Takes a moment, and says whether it works this time. */
    private fun MadeUpSafe.isSlowAndWorks(): Boolean {
        Thread.sleep(Random.nextLong(3))
        seals = Random.nextInt(3) > 0
        return seals
    }

    /** A page that says one thing after the other from several threads, and waits for its answers. */
    private class Threads(
        test: StartsPages,
        private val ui: HostUi,
        link: ScriptedLink,
        threads: CoroutineDispatcher,
    ) {
        private val answers = ConcurrentHashMap<Long, CompletableDeferred<Unit>>()
        private val bridge = madeUpBridge(threads)
        private val calls =
            bridge
                .to(MutableStateFlow(Bridged.shown(link)))
                .page(
                    PageCalls.ItsUi(
                        test.one.fingerprint,
                        MutableStateFlow(null),
                        ui.look,
                        ui.drafts,
                        nothingBetween(bridge),
                    ),
                ) { told ->
                    val said = JSONObject(told)
                    if (said["type"] == "answer") answers[said.getLong("id")]?.complete(Unit)
                }

        init {
            calls.hears(ScriptedView.HELLO)
        }

        suspend fun sends(
            id: Int,
            place: String,
            text: String,
        ) {
            calls.hears(draft(place, text))
            if (id % 2 == 0) delay(Random.nextLong(4))
            val answered = CompletableDeferred<Unit>().also { answers[id.toLong()] = it }
            calls.hears(draft(place, text + MARK))
            val press = press(id)
            calls.hears(
                """{"type":"ask","id":$id,"method":"POST","path":"/api/call/session_send",""" +
                    """"headers":{"swarmed-press":"${press.key}","swarmed-run":"${press.run}"},""" +
                    """"pieces":1}""",
            )
            calls.hears(ScriptedPage.piece(id.toLong(), "{}", last = true))
            answered.await()
            if (id % 3 == 0) calls.hears(draft(place, null))
        }

        suspend fun isTypedOnAndLeft() {
            var count = 0
            while (currentCoroutineContext().isActive) {
                calls.hears(draft(OTHER, "${count++}"))
                ui.drafts.isInUse(typing = Random.nextInt(4) > 0)
                if (count % 7 == 0) calls.keepsNow()
                delay(Random.nextLong(3))
            }
        }
    }

    private companion object {
        const val MESSAGE = "1/message/12"
        const val OTHER = "1/new-task/Garden shed"
        const val TEXT = "Please water the roses"
        const val MARK = ", sent"
        const val SENT = TEXT + MARK
        const val LANES = 3
        const val SENDS = 60
    }
}
