package dev.kauneckas.swarmed.hosts

import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64

/** What a host's file calls each thing that it has. None of these words ever changes: see [Entry]. */
internal object EntryFields {
    const val FORMAT = "format"
    const val ID = "id"
    const val RELAYS = "relays"
    const val NAME = "name"
    const val COLOUR = "colour"
    const val STANDS = "stands"
    const val SHOWN = "shown"
    const val KEY = "key"
    const val ASKED_KEY = "asked_key"
    const val ASKED_AT = "asked_at"
    const val ANSWERED_AT = "answered_at"
    const val PROFILE = "profile"
    const val LEFT = "left"
    const val REMOVED = "removed"
    const val SAID = "said"

    /** All that is kept for the notices of the host: see [noticesIn]. */
    const val NOTICES = "notices"
}

internal fun JSONObject.bytes(name: String): ByteArray? =
    if (has(name)) Base64.getDecoder().decode(getString(name)) else null

internal fun JSONObject.putBytes(
    name: String,
    bytes: ByteArray,
) {
    put(name, bytes.asText())
}

internal fun JSONObject.putLeft(profiles: Set<String>) {
    val left = EntryFields.LEFT
    if (profiles.isEmpty()) remove(left) else put(left, JSONArray(profiles))
}

internal fun ByteArray.asText(): String = Base64.getEncoder().encodeToString(this)
