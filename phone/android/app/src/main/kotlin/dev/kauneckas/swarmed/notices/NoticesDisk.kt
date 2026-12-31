package dev.kauneckas.swarmed.notices

import kotlinx.coroutines.flow.StateFlow

/** Where the [KeptNotices] of one host are kept. */
interface NoticesDisk {
    val now: StateFlow<KeptNotices>

    /**
     * Writes what [does] makes of what is kept now, and says whether the disk took it: if not, nothing is
     * changed. One change comes after the other, and one that began is not broken off when who asked for
     * it goes. Where [does] gives the same one back there is nothing to write.
     */
    suspend fun change(does: (KeptNotices) -> KeptNotices): Boolean
}

/*
 * What the push service has to say while there may be no link and no screen. It is only noted, and
 * settled as the next link comes up: see [Registering]. Another address may be told before that, by
 * [AddressJob].
 */

/** A push for the instance of this [name] could not be opened. */
internal suspend fun NoticesDisk.notesSpent(name: String): Boolean =
    change { kept -> kept.at(name) { spent() } }

/** The host found that nothing comes to where this [place] was. */
internal suspend fun NoticesDisk.notesGone(place: Place): Boolean =
    change { kept -> kept.at(place.instance.name) { ifAsIn(place) { spent() } } }

/**
 * The push service said by itself that this is the address of the instance of this [name] now, or that it
 * has none any more. It may say the one again that is kept.
 */
internal suspend fun NoticesDisk.notesAddress(
    name: String,
    now: PushAddress?,
): Boolean = change { kept -> kept.at(name) { hearsOf(now) } }
