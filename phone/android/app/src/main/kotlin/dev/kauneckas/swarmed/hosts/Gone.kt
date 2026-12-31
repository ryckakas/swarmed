package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.EntryFields.ASKED_AT
import dev.kauneckas.swarmed.hosts.EntryFields.ASKED_KEY
import dev.kauneckas.swarmed.hosts.EntryFields.COLOUR
import dev.kauneckas.swarmed.hosts.EntryFields.NAME
import dev.kauneckas.swarmed.hosts.EntryFields.REMOVED
import dev.kauneckas.swarmed.hosts.EntryFields.SHOWN
import dev.kauneckas.swarmed.hosts.EntryFields.STANDS

/*
 * What stays of a host that the phone is not paired with any more, by the host's word or by the
 * user's. All else is gone with the one write of it, so that an app that is killed right after that
 * has nothing left that it would take for a paired host.
 */

/** What the user knows it by, and what is still to be deleted elsewhere. */
private fun Entry.leftover(): Entry =
    Entry.of(id, pairing).with {
        put(NAME, name)
        put(COLOUR, colourWord)
        put(STANDS, EntryStands.Unpaired.word)
        putLeft(left + listOfNotNull(profile))
        putNotices(nothingButLeft(notices))
    }

/**
 * What stays of a host that said that the phone is not paired any more. It is shown to the user still,
 * as [shown] says.
 *
 * The host may be asked to pair just then: with the encrypted key [tried] in a try that began by [at],
 * or with one of which nobody knows yet how it ended. That key stays, since the host's user may be
 * saying yes to it.
 */
internal fun Entry.forgotten(
    tried: ByteArray?,
    at: Long,
): Entry =
    leftover().with {
        val asked = tried ?: askedKey
        put(SHOWN, shown)
        if (asked != null) {
            putBytes(ASKED_KEY, asked)
            put(ASKED_AT, if (tried == null) askedAt else at)
        }
    }

/**
 * What stays of a host that the user removed: no key at all, not even one of a try. An app that does
 * not know [REMOVED] takes it for a host that said that the phone is not paired.
 *
 * It may still have the phone on its list, or is asked just now to take it off, which [isLeaving] says.
 */
internal fun Entry.removed(isLeaving: Boolean): Entry =
    leftover().with(isLeaving) { put(REMOVED, Removed.MayBeListed.word) }

/**
 * With nothing to be told any more: the host took the phone off its list, or the user knows. So nobody
 * needs its name and its colour either.
 */
internal fun Entry.settled(): Entry =
    with(isLeaving = false) {
        put(REMOVED, Removed.Settled.word)
        put(NAME, "")
        remove(COLOUR)
    }

/** Without a word of the host's that the phone is off its list, which nobody waits for any more. */
internal fun Entry.notConfirmed(): Entry = with(isLeaving = false) {}

/** Without the profiles that are [gone]. */
internal fun Entry.without(gone: Set<String>): Entry = with { putLeft(left - gone) }

/** What there is to tell of a host that the user removed, in words that never change. */
internal enum class Removed(
    val word: String,
) {
    /**
     * It may still have the phone on its list of paired devices. It is written before the host is asked
     * to take it off, so that the user hears of it too if the app is killed meanwhile.
     */
    MayBeListed("may_be_listed"),

    /** Nothing. The file is there for what is still to be deleted elsewhere. */
    Settled("settled"),
}
