package dev.kauneckas.swarmed.page

import android.util.JsonWriter
import dev.kauneckas.swarmed.hosts.KnownHost
import java.io.StringWriter

/**
 * What the app says to a page, as the text of each message. The rules that both sides keep to are in
 * `crates/protocol/recorded/README.md`, with an example of each message in the folder beside it.
 */
internal object AppSays {
    /** Has the page close its top layer. */
    val BACK = message("back")

    /** That the link is up. */
    val UP = message("standing") { name("up").value(true) }

    /** That there is no link, since it is only being made or was just lost. */
    val DOWN = message("standing") { name("up").value(false) }

    /** That the host was tried and does not answer. */
    val SILENT = down("silent")

    /** That the phone has no network. */
    val OFFLINE = down("offline")

    /** That no relay was reached, so that nothing is known of the host. */
    val NO_RELAY = down("no-relay")

    /** That the relay does not take an app this old. */
    val APP_TOO_OLD = down("app-too-old")

    /** That the app does not try, for a while after a mistake of its own or for good. */
    val STOPPED = down("stopped")

    /** What a page is told of this app. */
    class ThisApp(
        val version: String,
        /** What it brings beyond the link to the host, by the names that a page asks for it by. */
        val offers: List<String> =
            listOf("drafts", "look", "notices", "own-screen", "photos", "share", "views"),
        /**
         * How the phone writes its times, which WebView does not go by. Without it the page writes them
         * as its language does. It counts until the page is loaded again.
         */
        val clock: PhoneClock? = null,
    )

    /** What earlier pages of the same host left with the app for the next one. */
    class Left(
        val look: PageLook? = null,
        val drafts: List<Draft> = emptyList(),
    )

    /**
     * The answer to a page's hello: the number to go by, or none if none fits, and what earlier pages
     * [left].
     */
    fun hello(
        picked: Long?,
        app: ThisApp,
        ui: String,
        host: KnownHost,
        left: Left,
    ): String =
        message("hello", left.length()) {
            if (picked != null) name("picked").value(picked)
            name("version").value(app.version)
            name("ui").value(ui)
            name("offers").beginArray()
            app.offers.forEach(::value)
            endArray()
            name("host").beginObject()
            name("name").value(host.name)
            name("colour").value(host.colour.word)
            endObject()
            app.clock?.let { name("clock").value(it.hours) }
            left.look?.let { look(it) }
            if (left.drafts.isNotEmpty()) drafts(left.drafts)
        }

    private fun Left.length() = (look?.text?.length ?: 0) + drafts.sumOf { it.text.length }

    private fun JsonWriter.look(look: PageLook) {
        name("look").beginObject()
        name("text").value(look.text)
        if (look.background != null) name("background").value(look.background)
        endObject()
    }

    private fun JsonWriter.drafts(drafts: List<Draft>) {
        name("drafts").beginArray()
        for (draft in drafts) {
            beginObject()
            name("place").value(draft.place)
            name("text").value(draft.text)
            endObject()
        }
        endArray()
    }

    /** The head of an answer, whose body follows in pieces. */
    fun answer(
        id: Long,
        status: Int,
        headers: Map<String, String>,
    ): String =
        message("answer") {
            name("id").value(id)
            name("status").value(status)
            name("headers").beginObject()
            for ((name, value) in headers) name(name).value(value)
            endObject()
        }

    fun piece(
        id: Long,
        text: String,
        last: Boolean,
    ): String =
        message("piece", text.length) {
            name("id").value(id)
            name("text").value(text)
            name("last").value(last)
        }

    /** That no answer comes, or no more of it. */
    fun failed(id: Long): String = message("failed") { name("id").value(id) }

    /** That a new page would get a newer UI, the one with this [fingerprint]. */
    fun ui(fingerprint: String): String = message("ui") { name("fingerprint").value(fingerprint) }

    /** That the document [view] did not come into its frame, by the id that the frame asked for. */
    fun viewFailed(view: String): String =
        message("view-failed", view.length) { name("view").value(view) }

    /** That the user may choose photos for the page's field that has this [word]: see [FieldWord]. */
    fun choose(word: String): String = message("choose") { name("word").value(word) }

    /** That the user pressed the notice of this [session], and wants to see it. */
    fun open(session: Long): String = message("open") { name("session").value(session) }
}

private fun down(cause: String): String =
    message("standing") {
        name("up").value(false)
        name("cause").value(cause)
    }

/** The [hours] that a phone writes its times in, as the user set it. */
internal enum class PhoneClock(
    val hours: Int,
) {
    Of12(hours = 12),
    Of24(hours = 24),
}

/** One message of this [type], with these [fields], the longest of which has about [length] letters. */
internal fun message(
    type: String,
    length: Int = 0,
    fields: JsonWriter.() -> Unit = {},
): String =
    json(length) {
        name("type").value(type)
        fields()
    }

/** An object in JSON with these [fields], the longest of which has about [length] letters. */
internal fun json(
    length: Int = 0,
    fields: JsonWriter.() -> Unit,
): String {
    val text = StringWriter(length + BESIDE_THE_LONGEST)
    JsonWriter(text).use {
        it.beginObject()
        it.fields()
        it.endObject()
    }
    return text.toString()
}

private const val BESIDE_THE_LONGEST = 128
