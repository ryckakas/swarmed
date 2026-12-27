package dev.kauneckas.swarmed.hosts

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.util.Base64

/**
 * One host as its file has it: where it is found, what the user calls it, how it stands, and the
 * phone's key for it, encrypted.
 *
 * - **There is room for two keys.** [key] is the one the host knows the phone by. [askedKey] is that
 *   of a try to pair of which nobody knows yet how it ended: the host's user may have said yes to it
 *   unheard. Only a yes puts it in the place of the other, so that no failed pairing loses a host.
 * - **What this version does not know stays in it** when it is written again. So a later one adds a
 *   field without a new [FORMAT], which is for a change that this one would misread.
 */
internal class Entry private constructor(
    private val fields: JSONObject,
) {
    init {
        // Another number says that this version would misread the rest.
        if (fields.getInt(FORMAT) != FORMAT_NUMBER) throw JSONException("another format")
    }

    val id = HostId(fields.bytes(ID) ?: throw JSONException("no host"))

    val relays: List<String> =
        fields.getJSONArray(RELAYS).let { relays -> List(relays.length(), relays::getString) }

    val name: String = fields.getString(NAME)

    /** None while the host is only asked, and for a colour that this version does not have. */
    val colour: HostColour? = HostColour.entries.find { it.word == fields.optString(COLOUR) }

    val stands: EntryStands =
        EntryStands.entries.find { it.word == fields.getString(STANDS) }
            ?: throw JSONException("it stands in no way that is known")

    /** The host with the highest was shown last. */
    val shown: Long = fields.getLong(SHOWN)

    val key: ByteArray? = fields.bytes(KEY)

    val askedKey: ByteArray? = fields.bytes(ASKED_KEY)

    /** When the last try with [askedKey] began, in milliseconds since 1970. */
    val askedAt: Long = fields.optLong(ASKED_AT)

    /** With the encrypted key of a try that begins at [at]. A host that is kept stays as it is. */
    fun asked(
        sealed: ByteArray,
        relays: List<String>,
        at: Long,
    ): Entry =
        with {
            putBytes(ASKED_KEY, sealed)
            put(ASKED_AT, at)
            if (stands == EntryStands.Asked) put(RELAYS, JSONArray(relays))
        }

    /** After a yes to the key in [sealed], which is the one key from now on. */
    fun paired(
        sealed: ByteArray,
        relays: List<String>,
        shown: Long,
    ): Entry =
        with {
            putBytes(KEY, sealed)
            put(RELAYS, JSONArray(relays))
            put(SHOWN, shown)
            put(STANDS, EntryStands.Paired.word)
            endTry()
        }

    /** Found at [relays] from now on, as the host itself said. */
    fun foundAt(relays: List<String>): Entry = with { put(RELAYS, JSONArray(relays)) }

    fun unpaired(): Entry = with { put(STANDS, EntryStands.Unpaired.word) }

    fun described(
        name: String,
        colour: HostColour?,
    ): Entry =
        with {
            put(NAME, name)
            put(COLOUR, colour?.word)
        }

    /** Without the key of a try that is over, or null if the host was only asked. */
    fun withoutTry(): Entry? = if (stands == EntryStands.Asked) null else with { endTry() }

    /** For the screens, once the phone was paired with it. */
    fun known(): KnownHost {
        val stands = if (stands == EntryStands.Paired) Stands.Paired else Stands.NotPaired
        return KnownHost(id, name, colour ?: HostColour.Grey, stands)
    }

    /** What its file holds. */
    fun written(): String = fields.toString()

    override fun toString(): String = "Entry($stands)"

    private fun with(change: JSONObject.() -> Unit): Entry =
        Entry(JSONObject(written()).apply(change))

    companion object {
        private const val FORMAT = "format"
        private const val FORMAT_NUMBER = 1
        private const val ID = "id"
        private const val RELAYS = "relays"
        private const val NAME = "name"
        private const val COLOUR = "colour"
        private const val STANDS = "stands"
        private const val SHOWN = "shown"
        private const val KEY = "key"
        private const val ASKED_KEY = "asked_key"
        private const val ASKED_AT = "asked_at"

        /** A host that nothing is known of yet. */
        fun of(id: HostId): Entry =
            Entry(
                JSONObject()
                    .put(FORMAT, FORMAT_NUMBER)
                    .put(ID, id.bytes().asText())
                    .put(RELAYS, JSONArray())
                    .put(NAME, "")
                    .put(STANDS, EntryStands.Asked.word)
                    .put(SHOWN, 0),
            )

        /**
         * What [Entry.written] gave. It throws a [JSONException] or an [IllegalArgumentException],
         * whose words may hold some of [text]: no log may have them.
         */
        fun read(text: String): Entry = Entry(JSONObject(text))

        private fun JSONObject.bytes(name: String): ByteArray? =
            if (has(name)) Base64.getDecoder().decode(getString(name)) else null

        private fun JSONObject.putBytes(
            name: String,
            bytes: ByteArray,
        ) {
            put(name, bytes.asText())
        }

        private fun JSONObject.endTry() {
            remove(ASKED_KEY)
            remove(ASKED_AT)
        }

        private fun ByteArray.asText(): String = Base64.getEncoder().encodeToString(this)
    }
}

/** How a host stands in its file, in words that never change. */
internal enum class EntryStands(
    val word: String,
) {
    /** The phone has a key for it, and nobody knows yet of a yes. It is shown nowhere. */
    Asked("asked"),
    Paired("paired"),

    /** The host said that the phone is not paired any more. */
    Unpaired("unpaired"),
}
