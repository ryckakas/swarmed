package dev.kauneckas.swarmed.page

import android.util.JsonReader
import android.util.JsonToken
import java.io.IOException
import kotlin.math.abs

/**
 * What a page says to the app. The rules that both sides keep to are in
 * `crates/protocol/recorded/README.md`, with an example of each message in the folder beside it.
 *
 * The page is a host's code, and an older or a newer one than the app. So nothing here trusts it, and
 * no message is ever quoted: not in a log, and not in the text of an exception.
 */
internal sealed interface PageSays {
    /** This is a new page, which speaks these protocol numbers. */
    class Hello(
        val speaks: List<Long>,
    ) : PageSays

    /** How many layers lie open, each of which a Back closes. */
    class Layers(
        val open: Int,
    ) : PageSays

    /** The user's look, for the app to give to the next page. */
    class Look(
        val look: PageLook,
    ) : PageSays

    /** The page has taken over what was typed, and hands over each change from now on. */
    data object Drafts : PageSays

    /** What was typed at one [place] and not sent. Without a [text] there is nothing there any more. */
    class Draft(
        val place: String,
        val text: String?,
    ) : PageSays

    /** What a newer app would add, a line each. */
    class Newer(
        val text: String,
    ) : PageSays

    /** The user asked on the page for the app's own screen. */
    data object OwnScreen : PageSays

    /** The user pressed "Try again" on the page. */
    data object Try : PageSays

    /** The page is about to open a field for photos, and waits for the word for it. */
    data object Choosing : PageSays

    /**
     * These [sessions] of the host wait for the user, and no other does.
     *
     * It gets the page nothing, and can only take away notices of the page's own host: none but the
     * page of the host that is shown has a say ([HostPages.waits]), and a list never has a notice
     * posted (`LastTold.heldTo`).
     */
    class Waiting(
        val sessions: Set<Long>,
    ) : PageSays

    /** Something about what other apps shared, which [PageShare] tells the page of. */
    sealed interface OfShares : PageSays

    /** The page knows what to do with a share. It says so before its first [Layers], or never. */
    data object KnowsShares : OfShares

    /** Something about the [share] with this number, which the app told the page of. */
    sealed interface OfAShare : OfShares {
        val share: Long
    }

    /** The user chose where it goes, and the page needs what is in it. */
    class ShareTake(
        override val share: Long,
    ) : OfAShare

    /** All of it is where the user wanted it. */
    class SharePlaced(
        override val share: Long,
    ) : OfAShare

    /** The user does not want it. */
    class ShareDropped(
        override val share: Long,
    ) : OfAShare

    /** The user turned away from it, or it could not be put where they wanted it. It stays. */
    class ShareLater(
        override val share: Long,
    ) : OfAShare

    /** Something about the ask that the page counts as [id]. */
    sealed interface OfAnAsk : PageSays {
        val id: Long
    }

    /** Asks for [path]. Its body follows in as many [pieces]. */
    class Ask(
        override val id: Long,
        val method: String,
        val path: String,
        /** By their names in small letters. */
        val headers: Map<String, String>,
        val pieces: Long,
    ) : OfAnAsk

    class Piece(
        override val id: Long,
        val text: String,
        val last: Boolean,
    ) : OfAnAsk

    /** The page's reader took so many pieces of the answer: one at least. */
    class Took(
        override val id: Long,
        val pieces: Long,
    ) : OfAnAsk

    class Stop(
        override val id: Long,
    ) : OfAnAsk

    /** An ask of which nothing but the [id] can be read. Passed over, it would wait for good. */
    class BrokenAsk(
        override val id: Long,
    ) : OfAnAsk

    /** The same of a piece. */
    class BrokenPiece(
        override val id: Long,
    ) : OfAnAsk
}

/**
 * The longest message that is read, in UTF-16 units. The page's pieces have a quarter of that, and
 * written into a message they are at most twice as long.
 */
internal const val LONGEST_MESSAGE = 1_048_576

/** What the page says with [text], or null for what is to be passed over. */
internal fun readPage(text: String): PageSays? {
    val said = if (text.length > LONGEST_MESSAGE) null else Fields.read(text)
    return when (val type = said?.text("type")) {
        "hello" -> said.hello()
        "layers" -> said.layers()
        "look" -> PageLook.of(said.text("text"), said.text("background"))?.let(PageSays::Look)
        "draft" -> said.text("place")?.let { PageSays.Draft(it, said.text("text")) }
        "newer" -> said.text("text")?.let(PageSays::Newer)
        "waiting" -> said.onlyNumbers("sessions")?.let { PageSays.Waiting(it.toSet()) }
        else -> WORDS[type] ?: said?.ofOne(type)
    }
}

/** The messages that say all there is to say by their type. */
private val WORDS =
    mapOf(
        "choosing" to PageSays.Choosing,
        "drafts" to PageSays.Drafts,
        "own-screen" to PageSays.OwnScreen,
        "shares" to PageSays.KnowsShares,
        "try" to PageSays.Try,
    )

/** What is about one share or one ask, by the number of that. */
private fun Fields.ofOne(type: String?): PageSays? = ofAShare(type) ?: ofAnAsk(type)

private fun Fields.ofAShare(type: String?): PageSays.OfAShare? {
    val share = whole("share")?.takeIf { it > 0 } ?: return null
    return when (type) {
        "share-take" -> PageSays.ShareTake(share)
        "share-placed" -> PageSays.SharePlaced(share)
        "share-dropped" -> PageSays.ShareDropped(share)
        "share-later" -> PageSays.ShareLater(share)
        else -> null
    }
}

private fun Fields.ofAnAsk(type: String?): PageSays.OfAnAsk? {
    val id = whole("id")?.takeIf { it > 0 } ?: return null
    return when (type) {
        "ask" -> ask(id) ?: PageSays.BrokenAsk(id)
        "piece" -> piece(id) ?: PageSays.BrokenPiece(id)
        "took" -> took(id)
        "stop" -> PageSays.Stop(id)
        else -> null
    }
}

private fun Fields.hello(): PageSays? = numbers("speaks")?.let(PageSays::Hello)

private fun Fields.layers(): PageSays? =
    whole("open")
        ?.takeIf { it >= 0 }
        ?.let { PageSays.Layers(it.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()) }

private fun Fields.ask(id: Long): PageSays.Ask? {
    val (method, path) = text("method") to text("path")
    val (headers, pieces) = texts("headers") to whole("pieces")
    val broken = method == null || path == null || headers == null || pieces == null || pieces < 0
    return if (broken) null else PageSays.Ask(id, method, path, headers, pieces)
}

private fun Fields.piece(id: Long): PageSays.Piece? {
    val (text, last) = text("text") to flag("last")
    return if (text == null || last == null) null else PageSays.Piece(id, text, last)
}

private fun Fields.took(id: Long): PageSays.Took? =
    whole("pieces")?.takeIf { it > 0 }?.let { PageSays.Took(id, it) }

/**
 * The fields of a message. A field that no message has is not kept, and one of another kind than the
 * app expects is as good as not there.
 *
 * It looks no deeper than a message goes, which is two levels. Whatever lies below is skipped by
 * Android's reader, which counts how deep it is and does not call itself: so no nesting is too deep.
 */
private class Fields(
    private val all: Map<String, Any?>,
) {
    fun text(name: String) = all[name] as? String

    fun whole(name: String) = all[name] as? Long

    fun flag(name: String) = all[name] as? Boolean

    fun texts(name: String) = (all[name] as? Texts)?.all

    fun numbers(name: String) = (all[name] as? Numbers)?.all

    /** Null if there is anything else among them, for a list that says something by what it lacks. */
    fun onlyNumbers(name: String) = (all[name] as? Numbers)?.takeIf { it.isAll }?.all

    private class Texts(
        val all: Map<String, String>,
    )

    private class Numbers(
        val all: List<Long>,
        /** Whether there was nothing else among them. */
        val isAll: Boolean,
    )

    companion object {
        private val KNOWN =
            setOf(
                "type",
                "id",
                "method",
                "path",
                "headers",
                "pieces",
                "text",
                "last",
                "speaks",
                "open",
                "background",
                "place",
                "sessions",
                "share",
            )

        /** The fields of the message [text], or null if it is no object in JSON, or more than one. */
        fun read(text: String): Fields? =
            try {
                JsonReader(text.reader()).use { it.message() }
            } catch (_: IOException) {
                null
            } catch (_: NumberFormatException) {
                // Half of an escaped letter, too.
                null
            }

        private fun JsonReader.message(): Fields? {
            if (peek() != JsonToken.BEGIN_OBJECT) return null
            val all = mutableMapOf<String, Any?>()
            eachField { name -> if (name in KNOWN) all[name] = value() else skipValue() }
            // Whatever follows is broken, and is said to be so by this.
            return Fields(all).takeIf { peek() == JsonToken.END_DOCUMENT }
        }

        private fun JsonReader.value(): Any? =
            when (peek()) {
                JsonToken.STRING -> nextString()
                JsonToken.NUMBER -> nextWhole()
                JsonToken.BOOLEAN -> nextBoolean()
                JsonToken.BEGIN_OBJECT -> nextTexts()
                JsonToken.BEGIN_ARRAY -> nextNumbers()
                else -> skipped()
            }

        /** A number as JavaScript has them, if it is whole and one that JavaScript can count to. */
        private fun JsonReader.nextWhole(): Long? {
            val number = nextDouble()
            return if (number % 1 == 0.0 && abs(number) <= COUNTS_TO) number.toLong() else null
        }

        /** Null if one of its values is no text. Names that differ in their letters' size are one. */
        private fun JsonReader.nextTexts(): Texts? {
            val all = mutableMapOf<String, String?>()
            eachField { name ->
                val text = if (peek() == JsonToken.STRING) nextString() else skipped()
                all[name.lowercase()] = text
            }
            val texts = all.mapNotNull { (name, text) -> text?.let { name to it } }.toMap()
            return if (texts.size == all.size) Texts(texts) else null
        }

        /** Its whole numbers. Anything else in it is something that the app does not know. */
        private fun JsonReader.nextNumbers(): Numbers {
            val all = mutableListOf<Long?>()
            beginArray()
            while (hasNext()) all += if (peek() == JsonToken.NUMBER) nextWhole() else skipped()
            endArray()
            return Numbers(all.filterNotNull(), isAll = null !in all)
        }

        private fun JsonReader.eachField(does: (String) -> Unit) {
            beginObject()
            while (hasNext()) does(nextName())
            endObject()
        }

        private fun JsonReader.skipped(): Nothing? {
            skipValue()
            return null
        }

        /** `Number.MAX_SAFE_INTEGER`. */
        private const val COUNTS_TO = 9_007_199_254_740_991.0
    }
}
