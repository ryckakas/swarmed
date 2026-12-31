package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.PushAddress
import org.json.JSONException
import org.json.JSONObject

/*
 * How the file of a host has what is kept for its notices: all of it in the one field
 * [EntryFields.NOTICES], in the words of [NoticesFields]. What this version does not know stays in there,
 * as in the rest of the file ([Entry]).
 */

/**
 * What [text] has, which is that field's. An address is what [opens] makes of it: where that gives none
 * there is no use in its place any more, and another is asked for over the next link.
 *
 * Without the field nobody ever turned them on. One that cannot be read counts as that too: the host
 * itself is not to be lost by it.
 */
internal fun noticesIn(
    text: String?,
    opens: (sealed: ByteArray, of: Instance) -> PushAddress?,
): KeptNotices =
    try {
        text?.let { JSONObject(it).notices(opens) } ?: KeptNotices()
    } catch (_: JSONException) {
        KeptNotices()
    } catch (_: IllegalArgumentException) {
        // Its address is no base64.
        KeptNotices()
    }

/** That the push service has to forget whatever it has, and nothing else. For a host that is gone. */
internal fun nothingButLeft(text: String?): String? =
    noticesIn(text) { _, _ -> null }.forgotten().writtenOver(null, sealed = null)

/** With nothing of the pairing before, but that the user wants notices if they did. */
internal fun afterPairingAnew(text: String?): String? =
    noticesIn(text) { _, _ -> null }.pairedAnew().writtenOver(null, sealed = null)

/** Whether the push service has nothing to hear of a host that is gone. */
internal fun isNothingLeft(text: String?): Boolean =
    noticesIn(text) { _, _ -> null }.forgotten().left.isEmpty()

/** With this kept for its notices, in place of what was. */
internal fun Entry.with(notices: String?): Entry = with { putNotices(notices) }

internal fun JSONObject.putNotices(text: String?) {
    put(EntryFields.NOTICES, text?.let(::JSONObject))
}
