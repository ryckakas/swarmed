package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.CoroutineContext

/** What the frames of a page are given, on threads that wait as WebView's do. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ViewsTest {
    private val link = ScriptedLink()
    private val host = MutableStateFlow(Bridged.shown(link))
    private val memory = memory()
    private val views = Views(host, Room(memory))

    @Test
    fun `a document comes from the page's own host, and may have eight megabytes`() {
        link.answers = { document("a view") }
        val document = checkNotNull(views.document("/1122"))
        assertEquals("a view", document.text())
        val asked = link.asked.single()
        assertEquals("/1122", (asked.what as Request.What.View).path)
        assertEquals(8L * 1024 * 1024, asked.atMost)
        assertNull(asked.press)
    }

    @Test
    fun `whatever else a host answers is no document`() {
        val answers =
            listOf(
                Asked.Answered(json(404, "{}")),
                Asked.Answered(Answer(201, emptyMap(), BODY)),
                Asked.Answered(Answer(200, mapOf("Content-Security-Policy" to "a\r\nb"), BODY)),
                AskFailed.TooLarge,
                AskFailed.NotPaired,
                AskFailed.NotUnderstood,
            )
        for (answer in answers) {
            link.answers = { answer }
            assertNull("$answer", views.document("/1122"))
        }
        assertEquals("each is asked for once", answers.size, link.asked.size)
        assertAllIsLeft()
    }

    @Test
    fun `the page's own check counts as no view, and what comes after it does`() {
        val ofAnApp = "connect-src https://api.example.com wss://api.example.com"
        for (others in listOf("", "; connect-src 'none'", "; $ofAnApp")) {
            Views(host, Room(memory)).use { views ->
                val ofCheck = "$OF_ALL; connect-src $VIEWS_ADDRESS; $FRAMED"
                link.answers = { document("the check", ofCheck) }
                assertEquals("the check", views.document("/check")?.text())
                assertFalse("the check alone", views.isUsed)
                link.answers = { document("a view", "$OF_ALL$others; $FRAMED") }
                assertEquals("a view", views.document("/1122")?.text())
                assertTrue("with $others", views.isUsed)
            }
        }
    }

    @Test
    fun `it is asked for once more if the link was lost, and not a third time`() {
        for (lost in listOf(AskFailed.NotSent, AskFailed.NoAnswer)) {
            link.asked.clear()
            link.answers = { if (link.asked.size == 1) lost else document("a view") }
            assertEquals("a view", views.document("/1122")?.text())
            assertEquals(2, link.asked.size)
            link.answers = { lost }
            assertNull(views.document("/1122"))
            assertEquals(4, link.asked.size)
        }
    }

    @Test
    fun `it takes its room in memory until WebView has closed it`() {
        link.answers = { document("a view") }
        val document = checkNotNull(views.document("/1122"))
        assertEquals(LEFT - "a view".length, memory.left())
        document.body.close()
        assertAllIsLeft()
        assertEquals("nothing of it is there any more", "", document.text())
        document.body.close()
        assertAllIsLeft()
    }

    @Test
    fun `what WebView never closed goes with the page`() {
        link.answers = { document("a view") }
        val all = List(3) { checkNotNull(views.document("/1122")) }
        views.close()
        assertAllIsLeft()
        assertEquals(listOf("", "", ""), all.map { it.text() })
        assertNull("and there is no more of it", views.document("/1122"))
        assertAllIsLeft()
    }

    /** As many as a conversation can bring at once. In which order is for [RoomTest]. */
    @Test
    fun `many come by themselves, two at a time`() {
        val underWay = AtomicInteger()
        val most = AtomicInteger()
        link.answers = { request ->
            most.accumulateAndGet(underWay.incrementAndGet(), ::maxOf)
            delay(5)
            underWay.decrementAndGet()
            document((request.what as Request.What.View).path)
        }
        val all = List(MANY) { later { views.document("/$it")?.text() } }
        assertEquals(List(MANY) { "/$it" }, all.map { it.comes() })
        assertEquals(2, most.get())
    }

    @Test
    fun `all that wait end at once as the page goes, those in line too`() {
        link.answers = { awaitCancellation() }
        val all = List(MANY) { later { views.document("/$it") } }
        waits(2)
        views.close()
        for (one in all) assertNull(one.comes())
        assertEquals("nothing more is asked for", 2, link.asked.size)
        assertAllIsLeft()
    }

    /**
     * Each hears by itself that nobody wants it any more, and may come to its turn before that. Here
     * the page goes right then, on the very thread that would hear of it.
     */
    @Test
    fun `whatever comes to its turn as the page goes is not asked for, nor a second time`() {
        val goes =
            listOf<(Views) -> Unit>(
                { it.close() },
                { host.value = Shown.OnHost(host.value.host, MutableStateFlow(null)) },
            )
        val shown = host.value
        link.answers = { AskFailed.NotSent }
        for (go in goes) {
            for (before in 0..1) {
                host.value = shown
                link.asked.clear()
                lateinit var views: Views
                var turns = 0
                val turn = Turns { if (turns++ == before) go(views) }
                views = Views(host, Room(memory(copies = turn)))
                assertNull(views.document("/1122"))
                assertEquals("asked for before that", before, link.asked.size)
            }
        }
    }

    /** Runs all right where it is, each after [first]. */
    private class Turns(
        private val first: () -> Unit,
    ) : CoroutineDispatcher() {
        override fun dispatch(
            context: CoroutineContext,
            block: Runnable,
        ) {
            first()
            block.run()
        }
    }

    @Test
    fun `a page that waits gets none, and has them once its host is shown again`() {
        link.answers = { awaitCancellation() }
        val all = List(MANY) { later { views.document("/$it") } }
        waits(2)
        val shown = host.value
        host.value = Shown.OnHost(shown.host, MutableStateFlow(null))
        for (one in all) assertNull(one.comes())
        assertNull(views.document("/1122"))
        link.answers = { document("a view") }
        host.value = shown
        assertNotNull(views.document("/1122"))
    }

    /** What a thread of WebView's comes to, which is another than the test's. */
    private fun <T> later(does: () -> T): CompletableFuture<T> =
        CompletableFuture<T>().also { future ->
            Thread { future.complete(does()) }.apply { isDaemon = true }.start()
        }

    private fun <T> CompletableFuture<T>.comes(): T = get(LONGEST, TimeUnit.SECONDS)

    /** Returns once so [many] have been asked for. */
    private fun waits(many: Int) {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(LONGEST)
        while (link.asked.size < many && System.nanoTime() < end) Thread.sleep(1)
        assertEquals(many, link.asked.size)
    }

    private fun memory(copies: CoroutineDispatcher = Dispatchers.Default) =
        Memory(Room.mostHeld(LARGE_HEAP), copies)

    private fun assertAllIsLeft() = assertEquals(LEFT, memory.left())

    private fun Document.text() = String(body.readBytes())

    private companion object {
        val BODY = "a view".toByteArray()
        val LEFT = Room.mostHeld(LARGE_HEAP)
        const val MANY = 14
        const val LONGEST = 5L
        const val OF_ALL = "default-src 'none'; style-src 'unsafe-inline'"
        const val FRAMED = "sandbox allow-scripts; frame-ancestors $PAGE_ADDRESS"

        fun document(text: String): Asked =
            Asked.Answered(Answer(200, emptyMap(), text.toByteArray()))

        /** As a host sends one: `phone_asks.rs` in `crates/serve` holds how the check's reads. */
        fun document(
            text: String,
            policy: String,
        ): Asked {
            val headers = mapOf("Content-Security-Policy" to policy)
            return Asked.Answered(Answer(200, headers, text.toByteArray()))
        }
    }
}
