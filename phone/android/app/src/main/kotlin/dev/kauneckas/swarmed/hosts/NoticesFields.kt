package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.HostHas
import dev.kauneckas.swarmed.rust.WaitingKind

/** What a host's file calls each thing that is kept for its notices. None of these words ever changes. */
internal object NoticesFields {
    const val ON = "on"
    const val OFF_THERE = "off_there"

    /** What the push service has still to forget: a list of what [INSTANCE] has. */
    const val LEFT = "left"
    const val INSTANCE = "instance"
    const val NAME = "name"
    const val SIGNER = "signer"

    /** Encrypted: the address, and what the pushes to it are encrypted with. */
    const val ADDRESS = "address"
    const val HOST_HAS = "host_has"
    const val TOLD_OFF = "told_off"
    const val REFUSED = "refused"
    const val OFF = "off"
    const val VERSION = "version"
    const val SPENT = "spent"
    const val NUMBER = "number"
    const val START = "start"
    const val WAITS = "waits"
    const val SESSION = "session"
    const val KIND = "kind"
    const val SINCE = "since"
}

internal fun HostHas.word(): String =
    when (this) {
        HostHas.No -> "no"
        HostHas.Perhaps -> "perhaps"
        HostHas.Yes -> "yes"
    }

internal fun WaitingKind.word(): String =
    when (this) {
        WaitingKind.NeedsYou -> "needs_you"
        WaitingKind.Failed -> "failed"
        WaitingKind.Finished -> "finished"
    }

/** Null for the word of a kind that this version does not know. */
internal fun kindOf(word: String): WaitingKind? = WaitingKind.entries.find { it.word() == word }
