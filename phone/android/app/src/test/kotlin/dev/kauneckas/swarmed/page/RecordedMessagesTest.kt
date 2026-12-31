package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.share.Missed
import dev.kauneckas.swarmed.share.Share
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** That the app reads and writes each message as it is recorded for both sides. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class RecordedMessagesTest {
    private val recorded =
        generateSequence(File("").absoluteFile, File::getParentFile)
            .map { File(it, "crates/protocol/recorded") }
            .first(File::isDirectory)

    private fun messages(from: String): Map<String, String> =
        File(recorded, "${SPOKEN.max()}/bridge")
            .listFiles()
            .orEmpty()
            .filter { it.name.startsWith(from) }
            .associate { it.name.removePrefix(from).removeSuffix(".json") to it.readText() }

    @Test
    fun `every message of the page's is read as it is meant`() {
        val read = messages("page-").mapValues { (_, text) -> readPage(text)?.told() }
        val press = "swarmed-press=$KEY swarmed-run=$RUN"
        val body = "content-type=application/json"
        val message =
            """{"id":12,"text":"Please water the roses 🌹","files":[],"sessions":[],""" +
                """"github":[],"elements":[]}"""
        val newer = JSONObject(messages("page-").getValue("newer")).getString("text")
        val look = JSONObject(messages("page-").getValue("look")).getString("text")
        val draft = JSONObject(messages("page-").getValue("draft")).getString("text")
        assertEquals(
            mapOf(
                "ask" to "ask 1 POST /api/call/session_events 1 $body",
                "ask-after-a-press" to "ask 4 POST /api/press 0 $press",
                "ask-events" to "ask 3 GET /api/events 0 ",
                "ask-press" to "ask 2 POST /api/call/session_send 1 $body $press",
                "choosing" to "choosing",
                "draft" to "draft 1/message/12 $draft",
                "draft-gone" to "draft 1/message/12 null",
                "drafts" to "drafts",
                "hello" to "hello [1]",
                "layers" to "layers 2",
                "look" to "look #1a1420 $look",
                "newer" to "newer $newer",
                "own-screen" to "own-screen",
                "piece" to "piece 2 true $message",
                "share-dropped" to "share-dropped 3",
                "share-later" to "share-later 3",
                "share-placed" to "share-placed 3",
                "share-take" to "share-take 3",
                "shares" to "shares",
                "stop" to "stop 3",
                "took" to "took 1 1",
                "try" to "try",
                "waiting" to "waiting [12, 15]",
                "waiting-none" to "waiting []",
            ),
            read.toSortedMap().toMap(),
        )
    }

    @Test
    fun `every message of the app's is written as it is recorded`() {
        val written = written()
        val recorded = messages("app-")
        assertEquals(recorded.keys.sorted(), written.keys.sorted())
        for ((name, text) in recorded) {
            assertEquals(name, JSONObject(text).plain(), JSONObject(written.getValue(name)).plain())
        }
    }

    @Test
    fun `the app speaks the numbers that there are examples of`() {
        val numbers = recorded.listFiles { file -> file.isDirectory }.orEmpty()
        assertEquals(numbers.map { it.name.toLong() }.toSet(), SPOKEN.toSet())
        val hello = readPage(messages("page-").getValue("hello")) as PageSays.Hello
        assertEquals(hello.speaks.toSet(), SPOKEN.toSet())
        val answer = JSONObject(messages("app-").getValue("hello"))
        assertEquals(answer.getLong("picked"), picked(hello.speaks))
    }

    @Test
    fun `what the app says of a press has the fields that a host's words have`() {
        val words = File(recorded, "${SPOKEN.max()}")
        val texts =
            mapOf(
                "done" to CameOf.Done(json(200, "null")),
                "done-refused" to
                    CameOf.Done(json(422, """{"error":"There is no session 12."}""")),
                "not-done" to CameOf.NotDone,
                "answer-gone" to CameOf.AnswerGone,
                "another-run" to CameOf.AnotherRun,
            )
        val names = words.list().orEmpty().filter { it.startsWith("host-press-") }
        assertEquals(names.toSet(), texts.keys.map { "host-press-$it.json" }.toSet())
        for ((name, came) in texts) {
            val host = JSONObject(File(words, "host-press-$name.json").readText())
            val app = JSONObject(String(checkNotNull(answerTo(came)).body))
            assertEquals(name, host.plain(), app.plain())
        }
    }

    private fun written(): Map<String, String> {
        val headers =
            mapOf("Cache-Control" to "no-store", "Content-Type" to "application/json")
        val texts = messages("app-").mapValues { (_, text) -> JSONObject(text).optString("text") }
        // The first app of all, which the first messages are of.
        val first = only()
        val look = (readPage(messages("page-").getValue("look")) as PageSays.Look).look
        val pieces =
            mapOf(
                "piece" to (1L to true),
                "piece-answer-gone" to (2L to true),
                "piece-events" to (3L to false),
                "piece-events-begun" to (3L to false),
                "piece-events-rest" to (3L to false),
                "piece-not-done" to (2L to true),
            )
        return pieces.mapValues { (name, of) ->
            AppSays.piece(of.first, texts[name].orEmpty(), of.second)
        } +
            mapOf(
                "answer" to AppSays.answer(1, 200, headers),
                "answer-refused" to AppSays.answer(2, 409, headers),
                "back" to AppSays.BACK,
                "choose" to AppSays.choose("k3v9x0q7w2m5t8b1"),
                "failed" to AppSays.failed(2),
                "hello" to first.hello(),
                "hello-with-a-look" to only("look").hello(look = look),
                "hello-with-own-screen" to only("own-screen").hello(),
                "hello-with-all-offers" to only("look", "own-screen", "photos").hello(look = look),
                "hello-with-drafts" to AppSays.ThisApp("0.1.0", FOUR).hello(drafts = drafts()),
                "hello-with-a-clock" to
                    AppSays.ThisApp("0.1.0", FOUR, clock = PhoneClock.Of24).hello(),
                "hello-with-views" to
                    AppSays.ThisApp("0.1.0", FOUR + "views", clock = PhoneClock.Of24).hello(),
                "hello-with-notices" to
                    AppSays.ThisApp("0.1.0", SIX, clock = PhoneClock.Of24).hello(),
                "hello-with-share" to AppSays.ThisApp("0.1.0", clock = PhoneClock.Of24).hello(),
                "open" to AppSays.open(12),
                "hello-without-a-number" to first.hello(picked = null),
                "standing-up" to AppSays.UP,
                "standing-down" to AppSays.DOWN,
                "standing-silent" to AppSays.SILENT,
                "standing-offline" to AppSays.OFFLINE,
                "standing-no-relay" to AppSays.NO_RELAY,
                "standing-app-too-old" to AppSays.APP_TOO_OLD,
                "standing-stopped" to AppSays.STOPPED,
                "ui" to AppSays.ui(NEWER_UI),
                "view-failed" to AppSays.viewFailed("11221122112211221122112211221122"),
            ) + ofShares()
    }

    private fun ofShares(): Map<String, String> {
        val text = "Water the roses 🌹\nhttps://example.com/roses?a=1&b=2"
        val images = listOf("/share/k3v9x0q7w2m5t8b1n4c6d0f2g", "/share/z9y8x7w6v5u4t3s2r1q0p9o8n")
        val both = Share(3, hasText = true, images = 2, missed = Missed(), isAgain = false)
        val one = Share(3, hasText = false, images = 1, missed = Missed(), isAgain = true)
        return mapOf(
            "share" to SaysOfShares.waits(both),
            "share-again" to SaysOfShares.waits(one),
            "share-content" to SaysOfShares.content(3, text, images),
            "share-content-without-text" to SaysOfShares.content(3, null, images.take(1)),
            "share-gone" to SaysOfShares.gone(3),
        )
    }

    /** An app that offers these, whatever the one of today does. */
    private fun only(vararg offers: String) = AppSays.ThisApp("0.1.0", offers.toList())

    private fun AppSays.ThisApp.hello(
        picked: Long? = 1,
        look: PageLook? = null,
        drafts: List<Draft> = emptyList(),
    ) = AppSays.hello(picked, this, ITS_UI, Bridged.host("Studio"), AppSays.Left(look, drafts))

    /** Those of the recorded message, one of which its page's own message has too. */
    private fun drafts(): List<Draft> {
        val all = JSONObject(messages("app-").getValue("hello-with-drafts")).getJSONArray("drafts")
        val said = readPage(messages("page-").getValue("draft")) as PageSays.Draft
        val drafts =
            List(all.length()) {
                val draft = all.getJSONObject(it)
                Draft(draft.getString("place"), draft.getString("text"), changedAt = 0)
            }
        assertEquals(said.text, drafts.single { it.place == said.place }.text)
        return drafts
    }

    private fun PageSays.told(): String =
        when (this) {
            is PageSays.Hello -> "hello $speaks"
            is PageSays.Layers -> "layers $open"
            is PageSays.Look -> "look ${look.background} ${look.text}"
            is PageSays.Drafts -> "drafts"
            is PageSays.Draft -> "draft $place $text"
            is PageSays.Newer -> "newer $text"
            is PageSays.OwnScreen -> "own-screen"
            is PageSays.Try -> "try"
            is PageSays.Choosing -> "choosing"
            is PageSays.Waiting -> "waiting $sessions"
            is PageSays.OfShares -> told()
            is PageSays.OfAnAsk -> told()
        }

    private fun PageSays.OfShares.told(): String =
        when (this) {
            is PageSays.KnowsShares -> "shares"
            is PageSays.ShareTake -> "share-take $share"
            is PageSays.SharePlaced -> "share-placed $share"
            is PageSays.ShareDropped -> "share-dropped $share"
            is PageSays.ShareLater -> "share-later $share"
        }

    private fun PageSays.OfAnAsk.told(): String =
        when (this) {
            is PageSays.Ask -> "ask $id $method $path $pieces ${headers.told()}"
            is PageSays.Piece -> "piece $id $last $text"
            is PageSays.Took -> "took $id $pieces"
            is PageSays.Stop -> "stop $id"
            is PageSays.BrokenAsk, is PageSays.BrokenPiece -> "broken"
        }

    private fun Map<String, String>.told() =
        toSortedMap().entries.joinToString(" ") { (name, value) -> "$name=$value" }

    private companion object {
        /** What an app offered before it showed views. */
        val FOUR = listOf("drafts", "look", "own-screen", "photos")

        /** What one offered before it took in what other apps share. */
        val SIX = listOf("drafts", "look", "notices", "own-screen", "photos", "views")
        const val ITS_UI = "5f1d7a84db00d2fce00b31a7fc73224f5f1d7a84db00d2fce00b31a7fc73224f"
        const val NEWER_UI = "a4c09e6b17d2538ff1e06b94cd72385aa4c09e6b17d2538ff1e06b94cd72385a"
    }
}
