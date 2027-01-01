package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.LARGE_HEAP
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.MayAsk
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.madeUpBridge
import dev.kauneckas.swarmed.madeUpShares
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.json.JSONArray
import org.json.JSONObject
import java.util.Collections

const val KEY = "77887788778877887788778877887788"
const val RUN = "9900990099009900"
val PRESS = Press(KEY, RUN)

/** One of many presses, by its number. */
fun press(number: Any) = Press("press-number-$number".padEnd(KEY.length, '-'), RUN)

val UP = Standing.Up(Welcome("0.4.41", listOf(1u), null), Way.Relay)

fun json(
    status: Int,
    body: String,
) = Answer(status, mapOf("Content-Type" to "application/json"), body.toByteArray())

fun said(body: String): Asked = Asked.Answered(json(200, body))

/** What a host says over its link, as a test has it. */
class ScriptedLink : MayAsk {
    /** Every request there was, in order. */
    val asked: MutableList<Request> = Collections.synchronizedList(mutableListOf())
    val askedAfter = mutableListOf<Press>()
    var answers: suspend (Request) -> Asked = { said("null") }
    var comesOf: suspend (Press) -> CameOf = { CameOf.NotDone }
    var tells: Flow<Heard> = emptyFlow()

    /** Of an answer that is larger than was asked for the app gets nothing, as Rust has it. */
    override suspend fun ask(request: Request): Asked {
        asked += request
        val came = answers(request)
        val size = (came as? Asked.Answered)?.answer?.body?.size ?: 0
        return if (size > (request.atMost ?: Long.MAX_VALUE)) AskFailed.TooLarge else came
    }

    override val events: Flow<Heard> get() = tells

    override suspend fun cameOf(press: Press): CameOf {
        askedAfter += press
        return comesOf(press)
    }

    val commands: List<String> get() =
        asked.mapNotNull { (it.what as? Request.What.Call)?.command }
}

/** The app with one host, whose pages are made up, or with [another] beside it. */
class Bridged private constructor(
    private val test: TestScope,
    val ui: OpenPage,
    private val files: HostUi,
    private val app: ForAll,
    name: String,
) {
    /** What all hosts of the app share. */
    private class ForAll(
        means: Bridge.Means,
        shares: Shares?,
    ) {
        val network = MutableStateFlow<Network>(Network.There(1))
        var isIn24Hours = true
        val bridge =
            madeUpBridge(
                means.beside,
                network,
                means,
                shares ?: madeUpShares(means.beside),
            ) { isIn24Hours }
    }

    internal constructor(
        test: TestScope,
        ui: OpenPage,
        files: HostUi,
        heap: Long = LARGE_HEAP,
        copies: CoroutineDispatcher = StandardTestDispatcher(test.testScheduler),
        shares: Shares? = null,
    ) : this(
        test,
        ui,
        files,
        ForAll(
            Bridge.Means(StandardTestDispatcher(test.testScheduler), heap, copies),
            shares,
        ),
        "Studio",
    )

    val network get() = app.network
    var isIn24Hours by app::isIn24Hours
    val link = ScriptedLink()
    val stands = MutableStateFlow<Standing?>(UP)
    val shown = MutableStateFlow(Shown.OnHost(host(name), stands, link))
    private val way = app.bridge.to(shown)

    /** How often a page asked for the app's own screen. */
    var left = 0
        private set

    /** How often the user pressed "Try again" on a page. */
    var tried = 0
        private set
    private val wishes = PageCalls.Wishes(leaves = { left++ }, tries = { tried++ })

    /** Each time that a page said which sessions wait, with those. */
    val waiting = mutableListOf<Set<Long>>()
    internal val notices = PageNotices { waiting += it }

    /** Whether the user has this host's page before them, or another host's. */
    val isSeen = MutableStateFlow(true)
    val isAway = MutableStateFlow(false)
    internal val share =
        PageShare(app.bridge.shares, isSeen, isAway, files.drafts::settles)
    private val between = PageCalls.Between(wishes, notices, share)

    /** A page that has said nothing yet. */
    fun loads(): ScriptedPage = ScriptedPage(test) { post -> way.page(ui, files, between, post) }

    /** A page after its hello, which was answered. */
    fun opens(): ScriptedPage =
        loads().apply {
            says("""{"type":"hello","speaks":[1]}""")
            log.clear()
        }

    /** Another host, whose pages have the same bridge. */
    fun another() = Bridged(test, ui, files, app, "Den")

    /** The app shows another host, so that this one has no link. */
    @OptIn(ExperimentalCoroutinesApi::class)
    fun waits() {
        shown.value = Shown.OnHost(shown.value.host, MutableStateFlow(null))
        test.runCurrent()
    }

    /** The app shows it again, over a new link to the same host. */
    @OptIn(ExperimentalCoroutinesApi::class)
    fun isBack() {
        shown.value = Shown.OnHost(shown.value.host, stands, link)
        test.runCurrent()
    }

    companion object {
        fun host(name: String) =
            KnownHost(HostId(ByteArray(32)), name, HostColour.Blue, Stands.Paired)

        /** A host whose [link] is up. */
        fun shown(link: MayAsk) = Shown.OnHost(host("Studio"), MutableStateFlow(UP), link)
    }
}

/** A page that says what a test has it say, and notes what it is told. */
@OptIn(ExperimentalCoroutinesApi::class)
class ScriptedPage(
    private val test: TestScope,
    loads: ((String) -> Unit) -> PageCalls,
) {
    /** All that the page was told, in order. */
    val log = mutableListOf<JSONObject>()

    /** Whether its readers take each piece as it comes. */
    var takes = true
    val calls = loads(::hears)

    private fun hears(text: String) {
        val said = JSONObject(text)
        log += said
        if (takes && said["type"] == "piece") tookOf(said.getLong("id"))
    }

    fun says(text: String) {
        calls.hears(text)
        test.runCurrent()
    }

    fun tookOf(
        id: Long,
        pieces: Long = 1,
    ) = calls.hears("""{"type":"took","id":$id,"pieces":$pieces}""")

    fun took(
        id: Long,
        pieces: Long = 1,
    ) {
        tookOf(id, pieces)
        test.runCurrent()
    }

    /** It has this [text] at one [place], or nothing any more. */
    fun types(
        place: String,
        text: String?,
    ) = says(draft(place, text))

    fun stops(id: Long) = says("""{"type":"stop","id":$id}""")

    /** Asks, with [body] in as many pieces as there are, and returns once all has come of it. */
    fun asks(
        id: Long,
        path: String,
        method: String = "POST",
        press: Press? = null,
        body: List<String> = emptyList(),
    ) {
        val headers = JSONObject()
        if (body.isNotEmpty()) headers.put("content-type", "application/json")
        if (press != null) headers.put("swarmed-press", press.key).put("swarmed-run", press.run)
        val ask =
            JSONObject()
                .put("type", "ask")
                .put("id", id)
                .put("method", method)
                .put("path", path)
                .put("headers", headers)
                .put("pieces", body.size)
        calls.hears(ask.toString())
        body.forEachIndexed { at, text -> calls.hears(piece(id, text, at == body.lastIndex)) }
        test.runCurrent()
    }

    fun presses(
        id: Long,
        press: Press = PRESS,
        command: String = "session_send",
        body: String = "{}",
    ) = asks(id, "/api/call/$command", press = press, body = listOf(body))

    fun reads(
        id: Long,
        command: String = "session_events",
    ) = asks(id, "/api/call/$command", body = listOf("{}"))

    fun listens(id: Long) = asks(id, "/api/events", "GET")

    fun told(type: String): List<JSONObject> = log.filter { it["type"] == type }

    /** What it was told of the ask [id]: `200 body`, `failed`, or what there is until then. */
    fun of(id: Long): String {
        val all = log.filter { it.optLong("id") == id }
        return all.joinToString("") {
            when (it["type"]) {
                "answer" -> "${it["status"]} "
                "piece" -> it.getString("text")
                else -> it.getString("type")
            }
        }
    }

    /** Whether the answer to [id] has come to its end. */
    fun isOver(id: Long): Boolean =
        log.any { it.optLong("id") == id && (it["type"] == "failed" || it.optBoolean("last")) }

    /** The word that says what came of the press [id], from the refusal it got. */
    fun pressOf(id: Long): Any? = JSONObject(of(id).substringAfter(' ')).opt("press")

    companion object {
        /** That it takes care of what is typed. */
        const val DRAFTS = """{"type":"drafts"}"""

        fun draft(
            place: String,
            text: String?,
        ): String =
            JSONObject()
                .put("type", "draft")
                .put("place", place)
                .putOpt("text", text)
                .toString()

        fun piece(
            id: Long,
            text: String,
            last: Boolean,
        ): String =
            JSONObject()
                .put("type", "piece")
                .put("id", id)
                .put("text", text)
                .put("last", last)
                .toString()
    }
}

/** What a page may see in JSON, to be compared whatever the order of the fields. */
fun Any?.plain(): Any? =
    when (this) {
        is JSONObject -> keys().asSequence().associateWith { get(it).plain() }
        is JSONArray -> List(length()) { get(it).plain() }
        is Int -> toLong()
        else -> this
    }

/** Tests over the bridge, with a UI that is really on the disk. */
@OptIn(ExperimentalCoroutinesApi::class)
open class StartsPages : StartsUi() {
    /** The pages of the one host of this app. */
    fun TestScope.bridges(app: StartedApp): Bridged {
        app.follows(ScriptedUiHost(one).apply { comes() })
        return Bridged(this, app.opens(), app.ui)
    }

    fun bridged(
        heap: Long = LARGE_HEAP,
        copies: CoroutineDispatcher? = null,
        does: suspend TestScope.(Bridged) -> Unit,
    ) = started { app ->
        val host = ScriptedUiHost(one)
        app.follows(host)
        host.comes()
        runCurrent()
        val copying = copies ?: StandardTestDispatcher(testScheduler)
        does(Bridged(this, app.opens(), app.ui, heap, copying))
    }
}
