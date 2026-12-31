package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushTried

/*
 * What a host's answers about notices say. The statuses are those of `crates/protocol/recorded/README.md`,
 * under "Pushes".
 */

/** An address, a key or a registration that the host never takes. */
internal const val NEVER_TAKEN = 400

/** Notices stand otherwise than the host said last. */
internal const val STANDS_OTHERWISE = 409

private const val TOO_SOON = 429

/**
 * What the host says where it could not do something, and lists for its user what. Of any other refusal
 * nothing is known, and that list says nothing of it.
 */
private val AT_FAULT = 500..599

/** What came of a sample, for the screen to say. */
internal enum class SampleCame {
    /** Google took it, and hands it to the phone. */
    Taken,

    /** The phone had to be set up anew, and is by now. The user may try again. */
    SetUpAnew,

    /** How notices stand is another thing by now than it was, and keeps a sample from coming. */
    SeeSwitch,

    /** The host did not reach Google, or that did not take it now. */
    GoogleNotReached,

    /** The last one was less than ten seconds ago. */
    TooSoon,

    /** The host could not do it, and its user has to look there. */
    HostAtFault,

    /** There is no link, so the host was not asked. */
    NotAsked,

    /** There is no answer that says it, so one may come or not. */
    NobodyKnows,
}

/** What it says, or null if the host has to be asked first how notices stand by now. */
internal fun PushTried.came(): SampleCame? =
    when (this) {
        is PushTried.Sent -> SampleCame.Taken
        is PushTried.NotReached -> SampleCame.GoogleNotReached
        is PushTried.Unknown -> SampleCame.NobodyKnows
        is PushTried.Gone, is PushFailed.TooOld -> null
        is PushFailed.Asked -> why.cameOfSample()
    }

private fun AskFailed.cameOfSample(): SampleCame? =
    when (this) {
        is AskFailed.NotSent,
        is AskFailed.NotDone,
        is AskFailed.NotPaired,
        -> {
            SampleCame.NotAsked
        }

        is AskFailed.NoAnswer,
        is AskFailed.AnswerGone,
        is AskFailed.TooLarge,
        is AskFailed.NotUnderstood,
        is Broke,
        -> {
            SampleCame.NobodyKnows
        }

        is AskFailed.Refused -> {
            when (status) {
                STANDS_OTHERWISE -> null
                TOO_SOON -> SampleCame.TooSoon
                in AT_FAULT -> SampleCame.HostAtFault
                else -> SampleCame.NobodyKnows
            }
        }
    }

/** The status that the host refused it with, or null if it did not. */
internal fun PushDone.status(): Int? =
    ((this as? PushFailed.Asked)?.why as? AskFailed.Refused)?.status

/** Whether it is certain that the host did not do it. */
internal fun PushDone.isNotDone(): Boolean =
    when (this) {
        is PushDone.Done -> false
        is PushFailed.TooOld -> true
        is PushFailed.Asked -> why.isNotDone()
    }

private fun AskFailed.isNotDone(): Boolean =
    when (this) {
        is AskFailed.NotSent,
        is AskFailed.NotDone,
        is AskFailed.NotPaired,
        is AskFailed.Refused,
        -> true

        is AskFailed.NoAnswer,
        is AskFailed.AnswerGone,
        is AskFailed.TooLarge,
        is AskFailed.NotUnderstood,
        is Broke,
        -> false
    }

/** What is in the way after this, or null if nothing is known to be. */
internal fun PushFailed.found(): NoticesStand? =
    when (this) {
        is PushFailed.TooOld -> NoticesStand.HostTooOld
        is PushFailed.Asked -> why.found()
    }

private fun AskFailed.found(): NoticesStand? =
    when (this) {
        is AskFailed.Refused -> NoticesStand.HostAtFault.takeIf { status in AT_FAULT }

        is AskFailed.NotUnderstood, is AskFailed.TooLarge -> NoticesStand.AppNotUnderstood

        is AskFailed.NotSent,
        is AskFailed.NotDone,
        is AskFailed.NotPaired,
        is AskFailed.NoAnswer,
        is AskFailed.AnswerGone,
        is Broke,
        -> null
    }
