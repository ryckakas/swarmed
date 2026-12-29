package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import java.io.File
import java.util.Collections
import java.util.concurrent.CompletableFuture
import kotlin.concurrent.thread

const val POLICY = "default-src 'self'; frame-src https://views.example"

/** One version of a UI, called [name]. Two of them share the names of some files and no content. */
class MadeUpUi(
    val name: String,
    more: Int = 6,
) {
    /** Every file but the fingerprint and the list. */
    val files: Map<String, ByteArray> =
        listOf("assets/main.js", "assets/main.css", "assets/$name.js", "font.woff2")
            .plus(List(more) { "assets/part-$it.js" })
            .plus(ROOT_PAGE)
            .associateWith { "$it of $name".toByteArray() }

    val listed: List<String> = (files.keys - ROOT_PAGE).sorted()

    val list: String = listed.joinToString("") { "${sha256(files.getValue(it))} $it\n" }

    val fingerprint: String = sha256(list.toByteArray() + files.getValue(ROOT_PAGE))

    val up = Standing.Up(Welcome("0.4.41", listOf(1u), fingerprint), Way.Relay)

    fun answers(path: String): Answer =
        when (val name = path.removePrefix("/")) {
            FINGERPRINT_FILE -> answer(fingerprint.toByteArray(), "text/plain")
            LIST_FILE -> answer(list.toByteArray(), "text/plain")
            else -> files[name]?.let { answer(it, type(name)) } ?: refusal(404)
        }

    companion object {
        fun type(name: String): String =
            when (name.substringAfterLast('.')) {
                "html" -> "text/html"
                "js" -> "text/javascript"
                "css" -> "text/css"
                else -> "font/woff2"
            }

        fun answer(
            body: ByteArray,
            type: String,
        ) = Answer(200, mapOf("Content-Type" to type, "Content-Security-Policy" to POLICY), body)

        fun refusal(status: Int) =
            Answer(status, mapOf("Content-Type" to "application/json"), "{}".toByteArray())
    }
}

/** A host that hands out [ui], unless [instead] has something else to say. */
class ScriptedUiHost(
    var ui: MadeUpUi,
) : AsksHost {
    /** Each path that was asked for, in order. */
    val asked: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** Called with the path of each ask, before it is answered. Null has the host answer. */
    var instead: suspend (String) -> Asked? = { null }

    val link = MutableStateFlow<Standing?>(Standing.Reaching(null))

    /** How many bytes the last answer to each path could have. */
    val limits: MutableMap<String, Long> = Collections.synchronizedMap(mutableMapOf())

    override suspend fun file(
        path: String,
        atMost: Long,
    ): Asked {
        asked += path
        limits[path] = atMost
        val came = instead(path) ?: Asked.Answered(ui.answers(path))
        val isTooLarge = came is Asked.Answered && came.answer.body.size > atMost
        return if (isTooLarge) AskFailed.TooLarge else came
    }

    /** The link is up, and the host says that it has [ui]. */
    fun comes(ui: MadeUpUi = this.ui) {
        this.ui = ui
        link.value = ui.up
    }

    fun goes() {
        link.value = Standing.Reaching(null)
    }

    /** What was asked for since the last call. */
    fun askedSince(): List<String> = asked.toList().also { asked.clear() }

    /** Loses the link at the [count]th ask from now on, and answers no other until it is back. */
    fun losesTheLinkAt(count: Int) {
        var left = count
        instead = {
            if (left-- == 0) goes()
            if (left < 0) AskFailed.NoAnswer else null
        }
    }
}

/** The app from one start to the next, with the UI of one host in [folder]. */
@OptIn(ExperimentalCoroutinesApi::class)
class StartedApp(
    private val test: TestScope,
    private val folder: File,
    val made: MadeUpFiles = MadeUpFiles(),
) {
    val disk = HeldDisk(StandardTestDispatcher(test.testScheduler))
    val files = made.inside(folder, disk)
    val ui = files.of(MadeUpFiles.host(HOST))

    /** What was typed and not sent, as the disk has it now. */
    val typed get() = made.typed(folder, MadeUpFiles.host(HOST))

    init {
        test.runCurrent()
    }

    /** Follows the host's link as it stands, until the job is cancelled. */
    fun follows(host: ScriptedUiHost): Job =
        test.backgroundScope
            .launch { ui.follow(host.link, host) }
            .also { test.runCurrent() }

    fun opens(): OpenPage = checkNotNull(ui.open()) { "there is nothing for a page" }

    companion object {
        val HOST = HostId(ByteArray(32) { it.toByte() })
    }
}

fun OpenPage.text(path: String): String? = file(path)?.text()

fun PageFile.text(): String = body.use { String(it.readBytes()) }

/** That the page gets every file of [ui], and each just as the host sent it. */
fun OpenPage.assertAllOf(ui: MadeUpUi) {
    assertEquals(ui.fingerprint, this.ui)
    for ((name, bytes) in ui.files) {
        val file = file("/$name")
        assertNotNull(name, file)
        assertEquals(name, String(bytes), file?.text())
        assertEquals(200, file?.status)
        assertEquals(MadeUpUi.type(name), file?.type)
        assertEquals(POLICY, file?.headers?.get("Content-Security-Policy"))
    }
    assertEquals(String(ui.files.getValue(ROOT_PAGE)), text("/"))
}

/** Asks on a thread of its own, as WebView does. By then the page has the file or waits for it. */
fun OpenPage.asks(path: String): CompletableFuture<String?> {
    val got = CompletableFuture<String?>()
    val asking = thread { got.complete(text(path)) }
    while (asking.state != Thread.State.TERMINATED && !asking.waits()) Thread.sleep(1)
    return got
}

private fun Thread.waits() = state == Thread.State.WAITING || state == Thread.State.TIMED_WAITING
