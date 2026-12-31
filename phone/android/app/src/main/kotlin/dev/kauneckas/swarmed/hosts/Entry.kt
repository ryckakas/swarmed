package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.EntryFields.ANSWERED_AT
import dev.kauneckas.swarmed.hosts.EntryFields.ASKED_AT
import dev.kauneckas.swarmed.hosts.EntryFields.ASKED_KEY
import dev.kauneckas.swarmed.hosts.EntryFields.COLOUR
import dev.kauneckas.swarmed.hosts.EntryFields.FORMAT
import dev.kauneckas.swarmed.hosts.EntryFields.ID
import dev.kauneckas.swarmed.hosts.EntryFields.KEY
import dev.kauneckas.swarmed.hosts.EntryFields.LEFT
import dev.kauneckas.swarmed.hosts.EntryFields.NAME
import dev.kauneckas.swarmed.hosts.EntryFields.NOTICES
import dev.kauneckas.swarmed.hosts.EntryFields.PROFILE
import dev.kauneckas.swarmed.hosts.EntryFields.RELAYS
import dev.kauneckas.swarmed.hosts.EntryFields.REMOVED
import dev.kauneckas.swarmed.hosts.EntryFields.SHOWN
import dev.kauneckas.swarmed.hosts.EntryFields.STANDS
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * One host as its file has it: where it is found, what the user calls it, how it stands, and the
 * phone's key for it, encrypted.
 *
 * - **There is room for two keys.** [key] is the one the host knows the phone by. [askedKey] is that
 *   of a try to pair of which nobody knows yet how it ended: the host's user may have said yes to it
 *   unheard. Only a yes puts it in the place of the other, so that no failed pairing loses a host.
 * - **What this version does not know stays in it** when it is written again. So a later one adds a
 *   field without a new [FORMAT], which is for a change that this one would misread. Only what stays
 *   of a host that is gone leaves it out ([forgotten], [removed]).
 */
internal class Entry private constructor(
    private val fields: JSONObject,
    /** How often the phone was paired with it since the app started, which no file has. */
    val pairing: Long,
    /** Whether the host is asked just now to take the phone off its list. No file has it either. */
    val isLeaving: Boolean,
) {
    init {
        // Another number says that this version would misread the rest.
        if (fields.getInt(FORMAT) != FORMAT_NUMBER) throw JSONException("another format")
    }

    val id = HostId(fields.bytes(ID) ?: throw JSONException("no host"))

    val relays: List<String> =
        fields.getJSONArray(RELAYS).let { relays -> List(relays.length(), relays::getString) }

    val name: String = fields.getString(NAME)

    /** None while the host is only asked. It may be one that this version does not have. */
    val colourWord: String? = fields.optString(COLOUR).ifEmpty { null }

    val colour: HostColour? = HostColour.entries.find { it.word == colourWord }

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

    /** What the host said of its version last, or null if this app never heard it. */
    val said: HostSaid? = fields.said()

    /** The later of [answeredAt] and the time of [said], to which it takes no link. */
    val reachedAt: Long? = listOfNotNull(answeredAt, fields.saidAt()).maxOrNull()

    /**
     * Whether all is gone that [forgotten] leaves out. An app from before it was written kept the rest
     * of a host that said that the phone is not paired.
     */
    val isForgotten: Boolean =
        stands == EntryStands.Unpaired && key == null && relays.isEmpty()

    /**
     * What there is to tell of it if the user removed it, or else null. An older app that pairs with it
     * anew leaves the word in there, where it says nothing any more.
     */
    val removed: Removed? =
        fields.optString(REMOVED).takeIf { it.isNotEmpty() && isForgotten }?.let { word ->
            Removed.entries.find { it.word == word } ?: Removed.MayBeListed
        }

    /** Whether the phone has it, for the user: not while it is only asked, nor once they removed it. */
    val isKnown: Boolean = stands != EntryStands.Asked && removed == null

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

    /** What is kept for its notices, as [noticesIn] reads it. */
    val notices: String? = fields.optJSONObject(NOTICES)?.toString()

    /** Whether its file is of no use to anybody any more. */
    val isOver: Boolean =
        removed == Removed.Settled &&
            left.isEmpty() &&
            askedKey == null &&
            isNothingLeft(notices)

    /**
     * With the encrypted key of a try that begins at [at]. A host that is kept stays as it is. One that
     * was being asked to take the phone off its list is not any more: the phone is another from now on.
     */
    fun asked(
        sealed: ByteArray,
        relays: List<String>,
        at: Long,
    ): Entry =
        with(isLeaving = false) {
            putBytes(ASKED_KEY, sealed)
            put(ASKED_AT, at)
            if (stands == EntryStands.Asked) put(RELAYS, JSONArray(relays))
        }

    /**
     * After a yes to the key in [sealed], which is the one key from now on. A host that the phone was
     * not paired with has its page in the profile [fresh], where nothing is of an earlier time.
     *
     * Its notices begin anew, also by the key that the phone had for it. The host may have revoked the
     * phone meanwhile, and its last push, which says so, may come late. Only by the instance that it is for
     * does the app know that it says nothing of this pairing.
     */
    fun paired(
        sealed: ByteArray,
        relays: List<String>,
        shown: Long,
        fresh: String,
    ): Entry =
        with(isLeaving = false, pairing = pairing + 1) {
            if (stands != EntryStands.Paired) {
                putLeft(left + listOfNotNull(profile))
                put(PROFILE, fresh)
            }
            putNotices(afterPairingAnew(notices))
            putBytes(KEY, sealed)
            put(RELAYS, JSONArray(relays))
            put(SHOWN, shown)
            put(STANDS, EntryStands.Paired.word)
            remove(REMOVED)
            endTry()
        }

    /** Shown last, which the highest [number] says. */
    fun shownAs(number: Long): Entry = with { put(SHOWN, number) }

    /**
     * With what was heard of the host [at] this time: that its link [was up][wasUp], and what it [said]
     * of its version, if anything.
     */
    fun heard(
        at: Long,
        said: HostSaid?,
        wasUp: Boolean,
    ): Entry =
        with {
            if (wasUp) put(ANSWERED_AT, at)
            if (said != null) putSaid(said, at)
        }

    /** Found at [relays] from now on, as the host itself said. */
    fun foundAt(relays: List<String>): Entry = with { put(RELAYS, JSONArray(relays)) }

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

    fun with(
        isLeaving: Boolean = this.isLeaving,
        pairing: Long = this.pairing,
        change: JSONObject.() -> Unit,
    ): Entry = Entry(JSONObject(written()).apply(change), pairing, isLeaving)

    private fun JSONObject.endTry() {
        remove(ASKED_KEY)
        remove(ASKED_AT)
    }

    companion object {
        private const val FORMAT_NUMBER = 1

        /** A host that nothing is known of yet. */
        fun of(
            id: HostId,
            pairing: Long = 0,
        ): Entry {
            val fields =
                JSONObject()
                    .put(FORMAT, FORMAT_NUMBER)
                    .put(ID, id.bytes().asText())
                    .put(RELAYS, JSONArray())
                    .put(NAME, "")
                    .put(STANDS, EntryStands.Asked.word)
                    .put(SHOWN, 0)
            return Entry(fields, pairing, isLeaving = false)
        }

        /**
         * What [Entry.written] gave. It throws a [JSONException] or an [IllegalArgumentException],
         * whose words may hold some of [text]: no log may have them.
         */
        fun read(text: String): Entry = Entry(JSONObject(text), pairing = 0, isLeaving = false)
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
        pairing = pairing,
        said = said,
        reached = reachedAt,
    )

/** For the screens, once the user removed it. */
internal fun Entry.removedHost(): RemovedHost =
    RemovedHost(id = id, name = name, colour = colour ?: HostColour.Grey, isAsked = isLeaving)

/** How a host stands in its file, in words that never change. */
internal enum class EntryStands(
    val word: String,
) {
    /** The phone has a key for it, and nobody knows yet of a yes. It is shown nowhere. */
    Asked("asked"),
    Paired("paired"),

    /** The host said that the phone is not paired any more, or the user removed it: see [Removed]. */
    Unpaired("unpaired"),
}
