package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.LastTold
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.rust.WaitingKind
import org.json.JSONArray
import org.json.JSONObject

/**
 * What a host's file has from now on in place of [text], with the address as [sealed] has it, or null if
 * there is nothing to keep. [noticesIn] reads it.
 */
internal fun KeptNotices.writtenOver(
    text: String?,
    sealed: ByteArray?,
): String? {
    val fields = JSONObject(text ?: "{}")
    fields.keepsIf(NoticesFields.ON, isOn)
    fields.keepsIf(NoticesFields.OFF_THERE, isOffThere)
    fields.keeps(NoticesFields.LEFT, left.map { it.written() })
    fields.keeps(place, sealed)
    fields.keeps(told)
    return if (fields.length() == 0) null else fields.toString()
}

/** Each field is there or not as this has it, so that none is left of a place that is over. */
private fun JSONObject.keeps(
    place: Place?,
    sealed: ByteArray?,
) {
    put(NoticesFields.INSTANCE, place?.instance?.written())
    put(NoticesFields.ADDRESS, sealed?.asText())
    put(NoticesFields.HOST_HAS, place?.hostHas?.word())
    put(NoticesFields.TOLD_OFF, place?.toldOff?.written())
    put(
        NoticesFields.REFUSED,
        place?.refused?.let {
            JSONObject()
                .put(NoticesFields.OFF, it.off.written())
                .put(NoticesFields.VERSION, it.version)
        },
    )
    keepsIf(NoticesFields.SPENT, place?.isSpent == true)
}

private fun JSONObject.keeps(told: LastTold) {
    put(NoticesFields.NUMBER, told.number)
    put(NoticesFields.START, told.start.takeIf { it != 0L })
    keeps(
        NoticesFields.WAITS,
        told.waits.map {
            JSONObject()
                .put(NoticesFields.SESSION, it.session)
                .put(NoticesFields.KIND, it.kind.word())
                .put(NoticesFields.SINCE, it.since)
        },
    )
}

private fun JSONObject.keeps(
    name: String,
    all: List<JSONObject>,
) {
    put(name, if (all.isEmpty()) null else JSONArray(all))
}

private fun JSONObject.keepsIf(
    name: String,
    isSo: Boolean,
) {
    put(name, if (isSo) true else null)
}

private fun Instance.written() =
    JSONObject().put(NoticesFields.NAME, name).put(NoticesFields.SIGNER, signer)

private fun Set<WaitingKind>.written() = JSONArray(map { it.word() })
