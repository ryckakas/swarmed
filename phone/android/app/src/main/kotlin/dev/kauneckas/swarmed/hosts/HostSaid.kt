package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.EntryFields.SAID
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Welcome
import org.json.JSONArray
import org.json.JSONObject

/**
 * What a host said of its version as the phone reached it.
 *
 * Which of the two has to be updated follows from it ([fit][dev.kauneckas.swarmed.rust.Rust.fit]) and
 * is kept nowhere: it is worked out as somebody looks, since it is another after an update of the app.
 */
data class HostSaid(
    /** Its Swarmed version, as `0.4.41`, or empty if it named none. */
    val version: String,
    /** The protocol numbers that it speaks. */
    val speaks: List<UInt>,
)

/** What the host said as its link came to stand like this, or null if that was nothing. */
internal fun Standing.said(): HostSaid? =
    when (this) {
        is Standing.Up -> welcome.said()
        is Standing.Over -> (why as? ReachFailed.VersionsDoNotFit)?.said()
        is Standing.Reaching, is Standing.Stopped, is Broke -> null
    }

internal fun Welcome.said() = HostSaid(version, speaks)

private fun ReachFailed.VersionsDoNotFit.said() = HostSaid(hostVersion, hostSpeaks)

/** What the field [SAID] of a host's file calls each thing in it. None of these words ever changes. */
private object SaidFields {
    const val VERSION = "version"
    const val SPEAKS = "speaks"
    const val AT = "at"
}

/** What a newer app has in there as well stays, as in the rest of the file. */
internal fun JSONObject.putSaid(
    said: HostSaid,
    at: Long,
) {
    val field = optJSONObject(SAID) ?: JSONObject()
    field.put(SaidFields.VERSION, said.version)
    field.put(SaidFields.SPEAKS, JSONArray(said.speaks.map { it.toLong() }))
    field.put(SaidFields.AT, at)
    put(SAID, field)
}

/**
 * What the host said last, or null if that was never heard. What cannot be read counts as never heard:
 * the next link says it anew, and the host is not to be lost by it.
 */
internal fun JSONObject.said(): HostSaid? {
    val field = optJSONObject(SAID)
    val version = field?.opt(SaidFields.VERSION) as? String
    val speaks = field?.optJSONArray(SaidFields.SPEAKS)?.numbers()
    return if (version == null || speaks == null) null else HostSaid(version, speaks)
}

/** When the host said that, in milliseconds since 1970, or null. */
internal fun JSONObject.saidAt(): Long? =
    optJSONObject(SAID)?.optLong(SaidFields.AT)?.takeIf { it > 0 }

/** Null if one of them is no protocol number. */
private fun JSONArray.numbers(): List<UInt>? {
    val all = List(length()) { (opt(it) as? Number)?.toString()?.toUIntOrNull() }
    return all.filterNotNull().takeIf { it.size == all.size }
}
