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
    val SILENT =
        message("standing") {
            name("up").value(false)
            name("cause").value("silent")
        }

    /** The answer to a page's hello: the number to go by, or none if none fits. */
    fun hello(
        picked: Long?,
        appVersion: String,
        ui: String,
        host: KnownHost,
    ): String =
        message("hello") {
            if (picked != null) name("picked").value(picked)
            name("version").value(appVersion)
            name("ui").value(ui)
            name("offers").beginArray().endArray()
            name("host").beginObject()
            name("name").value(host.name)
            name("colour").value(host.colour.word)
            endObject()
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

    private fun message(
        type: String,
        /** About how long the longest of its fields is. */
        length: Int = 0,
        fields: JsonWriter.() -> Unit = {},
    ): String =
        json(length) {
            name("type").value(type)
            fields()
        }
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
