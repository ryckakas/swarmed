package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.rust.WaitingKind

/** What a session's notice says of why it waits. */
internal fun WaitingKind.words(): Int =
    when (this) {
        WaitingKind.NeedsYou -> R.string.notice_needs_you
        WaitingKind.Failed -> R.string.notice_failed
        WaitingKind.Finished -> R.string.notice_finished
    }

/** The same with nothing beside it, where no name may be. */
internal fun WaitingKind.wordsAlone(): Int =
    when (this) {
        WaitingKind.NeedsYou -> R.string.notice_needs_you_alone
        WaitingKind.Failed -> R.string.notice_failed_alone
        WaitingKind.Finished -> R.string.notice_finished_alone
    }

/** What all of a kind are called in Android's settings. */
internal fun WaitingKind.called(): Int =
    when (this) {
        WaitingKind.NeedsYou -> R.string.notices_needs_you
        WaitingKind.Failed -> R.string.notices_failed
        WaitingKind.Finished -> R.string.notices_finished
    }
