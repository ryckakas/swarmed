package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.HostHas
import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.LastTold
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.notices.Refused
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.WaitingKind
import org.json.JSONObject

/** For [noticesIn], which catches what this throws of a text that is not as the app writes it. */
internal fun JSONObject.notices(opens: (ByteArray, Instance) -> PushAddress?): KeptNotices =
    KeptNotices(
        isOn = optBoolean(NoticesFields.ON),
        place = optJSONObject(NoticesFields.INSTANCE)?.instance()?.let { place(it, opens) },
        left = objects(NoticesFields.LEFT).map { it.instance() },
        isOffThere = optBoolean(NoticesFields.OFF_THERE),
        told =
            LastTold(
                number =
                    if (has(NoticesFields.NUMBER)) getLong(NoticesFields.NUMBER) else null,
                start = optLong(NoticesFields.START),
                waits = objects(NoticesFields.WAITS).mapNotNull { it.wait() }.toSet(),
            ),
    )

private fun JSONObject.place(
    instance: Instance,
    opens: (ByteArray, Instance) -> PushAddress?,
): Place {
    val sealed = bytes(NoticesFields.ADDRESS)
    val address = sealed?.let { opens(it, instance) }
    val refused = optJSONObject(NoticesFields.REFUSED)
    return Place(
        instance = instance,
        address = address,
        // A word that this version does not know may say that the host has it.
        hostHas =
            HostHas.entries.find { it.word() == optString(NoticesFields.HOST_HAS) }
                ?: HostHas.Perhaps,
        toldOff = kinds(NoticesFields.TOLD_OFF),
        refused =
            refused?.kinds(NoticesFields.OFF)?.let { off ->
                Refused(off, refused.optString(NoticesFields.VERSION))
            },
        isSpent = optBoolean(NoticesFields.SPENT) || (sealed != null && address == null),
    )
}

private fun JSONObject.instance() =
    Instance(getString(NoticesFields.NAME), getString(NoticesFields.SIGNER))

/** Null for a kind that this version does not know: it shows no notice of that either. */
private fun JSONObject.wait(): Wait? =
    kindOf(getString(NoticesFields.KIND))?.let { kind ->
        Wait(getLong(NoticesFields.SESSION), kind, getLong(NoticesFields.SINCE))
    }

private fun JSONObject.objects(name: String): List<JSONObject> =
    optJSONArray(name)?.let { all -> List(all.length(), all::getJSONObject) }.orEmpty()

/**
 * Null also where one is among them that this version does not know. What the host was told is not certain
 * then, and it is told once more.
 */
private fun JSONObject.kinds(name: String): Set<WaitingKind>? {
    val words = optJSONArray(name)?.let { all -> List(all.length(), all::getString) }
    return words?.mapNotNull(::kindOf)?.toSet()?.takeIf { it.size == words.size }
}
