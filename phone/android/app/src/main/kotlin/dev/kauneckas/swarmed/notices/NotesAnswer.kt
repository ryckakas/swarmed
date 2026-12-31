package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.WaitingKind

/**
 * Notes what [came] of telling a host where its notices go, with these kinds [off], by an app of this
 * [version]. It is the one rule for that, whoever told the host. [before] is the place as it was until
 * [Place.beingTold] was on the disk.
 *
 * - **It counts for the address that was told alone,** and only while the user wants notices of the same
 *   pairing.
 * - **What is not certain changes nothing.** The host may have the address, and the disk says so already.
 * - **What a host did not take is taken back only where nobody else has told it since.** A link that came
 *   up meanwhile may have, and what it heard is the newer word.
 */
internal suspend fun NoticesDisk.notesAnswer(
    came: PushDone,
    before: Place,
    off: Set<WaitingKind>,
    version: String,
): Boolean {
    val refused = if (came.status() == NEVER_TAKEN) Refused(off, version) else null
    return change { kept ->
        kept.at(before.instance.name) {
            ifAsIn(before) {
                when {
                    came is PushDone.Done -> taken(off)
                    came.isNotDone() && isBeingTold(before) -> asBefore(before, refused)
                    else -> this
                }
            }
        }
    }
}

/** Whether it is as [Place.beingTold] left the one of [before]. */
private fun Place.isBeingTold(before: Place): Boolean =
    hostHas == before.beingTold().hostHas && toldOff == null
