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
 *   field without a new [FORMAT], which is for a change that this one would misread. Only [forgotten]
 *   leaves it out.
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

    /** When a link to the host was last seen to be up, in milliseconds since 1970, or null. */
    val answeredAt: Long? = fields.optLong(ANSWERED_AT).takeIf { it > 0 }

    /**
     * Whether all is gone that [forgotten] leaves out. An app from before it was written kept the rest
     * of a host that said that the phone is not paired.
     */
    val isForgotten: Boolean =
        stands == EntryStands.Unpaired && key == null && relays.isEmpty()

    /**
     * The profile of WebView's that the host's page is in, or null if it has none. One that was paired
     * before each pairing had its own goes by the host's own name.
     */
    val profile: String? =
        fields
            .optString(PROFILE)
            .ifEmpty { id.hashed() }
            .takeUnless { isForgotten || stands == EntryStands.Asked }

    /** The profiles of WebView's that are still to be deleted: only a new start of the app can. */
    val left: Set<String> =
        fields
            .optJSONArray(LEFT)
            ?.let { all ->
                List(all.length(), all::getString)
            }.orEmpty()
            .toSet()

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

    /**
     * After a yes to the key in [sealed], which is the one key from now on. A host that the phone was
     * not paired with has its page in the profile [fresh], where nothing is of an earlier time.
     */
    fun paired(
        sealed: ByteArray,
        relays: List<String>,
        shown: Long,
        fresh: String,
    ): Entry =
        with {
            if (stands != EntryStands.Paired) {
                putLeft(left + listOfNotNull(profile))
                put(PROFILE, fresh)
            }
            putBytes(KEY, sealed)
            put(RELAYS, JSONArray(relays))
            put(SHOWN, shown)
            put(STANDS, EntryStands.Paired.word)
            endTry()
        }

    /** With a link that was up [at] this time. */
    fun answered(at: Long): Entry = with { put(ANSWERED_AT, at) }

    /** Found at [relays] from now on, as the host itself said. */
    fun foundAt(relays: List<String>): Entry = with { put(RELAYS, JSONArray(relays)) }

    /**
     * What stays of a host that said that the phone is not paired any more: what the user knows it by,
     * and what is still to be deleted elsewhere. All else is gone with this one write, so that an app
     * that is killed right after it has nothing left that it would take for a paired host.
     *
     * The host may be asked to pair just then: with the encrypted key [tried] in a try that began by
     * [at], or with one of which nobody knows yet how it ended. That key stays, since the host's user
     * may be saying yes to it.
     */
    fun forgotten(
        tried: ByteArray?,
        at: Long,
    ): Entry {
        val rest = of(id).fields
        rest
            .put(NAME, name)
            .put(COLOUR, fields.opt(COLOUR))
            .put(STANDS, EntryStands.Unpaired.word)
            .put(SHOWN, shown)
            .putLeft(left + listOfNotNull(profile))
        (tried ?: askedKey)?.let { asked ->
            rest.putBytes(ASKED_KEY, asked)
            rest.put(ASKED_AT, if (tried == null) askedAt else at)
        }
        return Entry(rest)
    }

    /** Without the profiles that are [gone]. */
    fun without(gone: Set<String>): Entry = with { putLeft(left - gone) }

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
        private const val ANSWERED_AT = "answered_at"
        private const val PROFILE = "profile"
        private const val LEFT = "left"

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

        private fun JSONObject.putLeft(profiles: Set<String>) {
            if (profiles.isEmpty()) remove(LEFT) else put(LEFT, JSONArray(profiles))
        }

        private fun JSONObject.endTry() {
            remove(ASKED_KEY)
            remove(ASKED_AT)
        }

        private fun ByteArray.asText(): String = Base64.getEncoder().encodeToString(this)
    }
}

/** For the screens, once the phone was paired with it. */
internal fun Entry.known(): KnownHost =
    KnownHost(
        id = id,
        name = name,
        colour = colour ?: HostColour.Grey,
        stands =
            when {
                !isForgotten -> Stands.Paired
                askedKey != null -> Stands.AskedAnew
                else -> Stands.NotPaired
            },
        profile = profile ?: id.hashed(),
        pairing = shown,
    )

/** How a host stands in its file, in words that never change. */
internal enum class EntryStands(
    val word: String,
) {
    /** The phone has a key for it, and nobody knows yet of a yes. It is shown nowhere. */
    Asked("asked"),
    Paired("paired"),

    /** The host said that the phone is not paired any more: see [Entry.forgotten]. */
    Unpaired("unpaired"),
}
