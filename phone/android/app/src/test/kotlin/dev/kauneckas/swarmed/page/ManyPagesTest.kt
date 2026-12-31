package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.copiesOneByOne
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import kotlin.random.Random
import kotlin.time.Duration.Companion.seconds

/** The same on the threads that the app really has, where nothing waits for its turn. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ManyPagesTest {
    private val made = ConcurrentHashMap<String, Int>()
    private val listeners = AtomicInteger()
    private val mostListeners = AtomicInteger()
    private val stands = MutableStateFlow<Standing?>(UP)
    private val link =
        ScriptedLink().apply {
            answers = { request ->
                request.press?.let { made.merge(it.key, 1, Int::plus) }
                delay(Random.nextLong(3))
                said("\"${"é🌹".repeat(Random.nextInt(60_000))}\"")
            }
            tells =
                flow {
                    mostListeners.accumulateAndGet(listeners.incrementAndGet(), ::maxOf)
                    try {
                        while (true) {
                            emit(Heard.Line("""{"ping":1}"""))
                            delay(1)
                        }
                    } finally {
                        listeners.decrementAndGet()
                    }
                }
        }

    private val shown = MutableStateFlow(Shown.OnHost(Bridged.host("Studio"), stands, link))

    /** Its folder is not there, so nothing is written. */
    private val nowhere = File("nowhere")
    private val disk = CoroutineScope(Job())
    private val look = KeptLook(File(nowhere, "look"), disk)
    private val drafts =
        KeptDrafts(
            DraftsDisk(DraftsFile(nowhere, HostId(ByteArray(32)), "", MadeUpSafe()), disk),
            disk,
            System::currentTimeMillis,
        )

    @Test
    fun `pages come and go while they press, and each press is made once`() =
        onThreads { bridge ->
            val changing = launch { comesAndGoes() }
            withTimeout(60.seconds) {
                val way = bridge.to(shown)
                val between = nothingBetween(bridge)
                repeat(PAGES) { number ->
                    way.shows(number, between)
                    // Fewer than may wait at once, so that none is refused.
                    comesTo((number - 10) * PRESSES)
                }
                comesTo(PAGES * PRESSES)
                while (listeners.get() > 0) delay(1)
            }
            changing.cancelAndJoin()
            assertEquals(PAGES * PRESSES, made.size)
            assertEquals(setOf(1), made.values.toSet())
            assertEquals("never two at once", 1, mostListeners.get())
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.Default,
        does: suspend CoroutineScope.(Bridge) -> Unit,
    ) = runBlocking(threads) {
        val means = Bridge.Means(threads, LARGE_HEAP, copiesOneByOne)
        does(madeUpBridge(threads, means = means))
    }

    private suspend fun comesAndGoes() {
        while (true) {
            stands.value = if (Random.nextBoolean()) UP else Standing.Reaching(null)
            delay(1)
        }
    }

    /** It listens, presses, and is gone at any moment. */
    private suspend fun Bridge.ToHost.shows(
        number: Int,
        between: PageCalls.Between,
    ) {
        lateinit var calls: PageCalls
        val ui = PageCalls.ItsUi("a", MutableStateFlow(null), look, drafts, between)
        calls = page(ui) { text -> tookOf(text)?.let(calls::hears) }
        calls.use {
            it.hears("""{"type":"hello","speaks":[1]}""")
            it.hears(ask(1, "GET", "/api/events", ""))
            for (id in 2L..PRESSES + 1L) {
                val key = press("$number-$id").key
                val names = """"swarmed-press":"$key","swarmed-run":"$RUN""""
                it.hears(ask(id, "POST", "/api/call/a", names))
            }
            delay(Random.nextLong(6))
        }
    }

    /** What a page says that takes every piece at once. */
    private fun tookOf(text: String): String? {
        val said = JSONObject(text)
        val piece = said["type"] == "piece"
        return if (piece) """{"type":"took","id":${said["id"]},"pieces":1}""" else null
    }

    private suspend fun comesTo(presses: Int) {
        while (made.size < presses) delay(1)
    }

    private fun ask(
        id: Long,
        method: String,
        path: String,
        headers: String,
    ) = """{"type":"ask","id":$id,"method":"$method","path":"$path",""" +
        """"headers":{$headers},"pieces":0}"""

    private companion object {
        const val PAGES = 60
        const val PRESSES = 10
    }
}
