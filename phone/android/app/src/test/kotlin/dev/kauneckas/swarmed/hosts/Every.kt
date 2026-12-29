package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome

/*
 * Every word there is that says how something went, for the tests that hold something of all of them.
 * Below each list is what does not compile once Rust has another, and what fails if the list lacks one.
 */

val everyReachFailed: List<ReachFailed> =
    listOf(
        ReachFailed.NotPaired,
        ReachFailed.TryAgain,
        ReachFailed.VersionsDoNotFit(Side.App, "9.0.0", listOf(3u, 2u)),
        ReachFailed.VersionsDoNotFit(Side.Host, "not paired", listOf(0u)),
    ).plus(Unreached.entries.map(ReachFailed::NotReached)).each(4) {
        when (it) {
            is ReachFailed.NotPaired -> 0
            is ReachFailed.TryAgain -> 1
            is ReachFailed.VersionsDoNotFit -> 2
            is ReachFailed.NotReached -> 3
        }
    }

val everyStanding: List<Standing> =
    listOf(Standing.Reaching(null), Standing.Stopped, Broke("kept.rs"))
        .plus(everyReachFailed.map(Standing::Reaching))
        .plus(everyReachFailed.map(Standing::Over))
        .plus(Way.entries.map { Standing.Up(Welcome("not paired", listOf(1u), null), it) })
        .each(5) {
            when (it) {
                is Standing.Reaching -> 0
                is Standing.Up -> 1
                is Standing.Over -> 2
                is Standing.Stopped -> 3
                is Broke -> 4
            }
        }

val everyFit: List<Fit> =
    listOf(Fit.Fits, Broke("fits.rs:1"))
        .plus(Side.entries.map(Fit::Behind))
        .plus(Side.entries.map(Fit::Apart))
        .each(4) {
            when (it) {
                is Fit.Fits -> 0
                is Fit.Behind -> 1
                is Fit.Apart -> 2
                is Broke -> 3
            }
        }

/** Numbers for which [madeUpFit] says this. No host has such ones. */
fun Fit.speaks(): List<UInt> = listOf(MADE_UP + everyFit.indexOf(this).toUInt())

/** Of all other numbers that nobody has to be updated. */
fun madeUpFit(speaks: List<UInt>): Fit {
    val place = speaks.firstOrNull()?.takeIf { it >= MADE_UP }?.minus(MADE_UP)
    return place?.let { everyFit[it.toInt()] } ?: Fit.Fits
}

private const val MADE_UP = 100u

val everyAskFailed: List<AskFailed> =
    listOf(
        AskFailed.NotSent,
        AskFailed.NoAnswer,
        AskFailed.NotDone,
        AskFailed.AnswerGone,
        AskFailed.NotPaired,
        AskFailed.TooLarge,
        AskFailed.NotUnderstood,
        AskFailed.Refused(401, "not paired"),
        Broke("asking.rs:1"),
    ).each(9) {
        when (it) {
            is AskFailed.NotSent -> 0
            is AskFailed.NoAnswer -> 1
            is AskFailed.NotDone -> 2
            is AskFailed.AnswerGone -> 3
            is AskFailed.NotPaired -> 4
            is AskFailed.TooLarge -> 5
            is AskFailed.NotUnderstood -> 6
            is AskFailed.Refused -> 7
            is Broke -> 8
        }
    }

val everyCameOf: List<CameOf> =
    listOf(
        CameOf.Done(Answer(401, emptyMap(), """{"error":"not paired"}""".toByteArray())),
        CameOf.NotDone,
        CameOf.AnswerGone,
        CameOf.TooLarge,
        CameOf.AnotherRun,
        CameOf.NotPaired,
        CameOf.NotSent,
        CameOf.NoAnswer,
        CameOf.NotUnderstood,
        CameOf.Refused(403, "not paired"),
        Broke("asking.rs:2"),
    ).each(11) {
        when (it) {
            is CameOf.Done -> 0
            is CameOf.NotDone -> 1
            is CameOf.AnswerGone -> 2
            is CameOf.TooLarge -> 3
            is CameOf.AnotherRun -> 4
            is CameOf.NotPaired -> 5
            is CameOf.NotSent -> 6
            is CameOf.NoAnswer -> 7
            is CameOf.NotUnderstood -> 8
            is CameOf.Refused -> 9
            is Broke -> 10
        }
    }

val everyPairFailed: List<PairFailed> =
    listOf(
        PairFailed.Used,
        PairFailed.Expired,
        PairFailed.Unanswered,
        PairFailed.Refused,
        PairFailed.Ended,
        PairFailed.NotKnown,
        PairFailed.VersionsDoNotFit(Side.App, "9.0.0"),
        PairFailed.TryAgain,
        PairFailed.Stopped,
        Broke("pairing.rs:1"),
    ).plus(Unreached.entries.map(PairFailed::NotReached)).each(11) {
        when (it) {
            is PairFailed.Used -> 0
            is PairFailed.Expired -> 1
            is PairFailed.Unanswered -> 2
            is PairFailed.Refused -> 3
            is PairFailed.Ended -> 4
            is PairFailed.NotKnown -> 5
            is PairFailed.VersionsDoNotFit -> 6
            is PairFailed.NotReached -> 7
            is PairFailed.TryAgain -> 8
            is PairFailed.Stopped -> 9
            is Broke -> 10
        }
    }

/** The list itself, once it has one of each of the [count] kinds that [place] tells apart. */
private fun <T> List<T>.each(
    count: Int,
    place: (T) -> Int,
): List<T> {
    check(map(place).toSet() == (0 until count).toSet()) { "one of the kinds is not in the list" }
    return this
}
