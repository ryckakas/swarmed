package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import dev.kauneckas.swarmed.rust.generated.AskException
import dev.kauneckas.swarmed.rust.generated.BadCode
import dev.kauneckas.swarmed.rust.generated.BadHost
import dev.kauneckas.swarmed.rust.generated.BadKey
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.CameOfException
import dev.kauneckas.swarmed.rust.generated.NoHandle
import dev.kauneckas.swarmed.rust.generated.PairException
import dev.kauneckas.swarmed.rust.generated.ReachError
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import dev.kauneckas.swarmed.rust.generated.Answer as RustAnswer
import dev.kauneckas.swarmed.rust.generated.CameOf as RustCameOf
import dev.kauneckas.swarmed.rust.generated.Fit as RustFit
import dev.kauneckas.swarmed.rust.generated.Host as RustHost
import dev.kauneckas.swarmed.rust.generated.RelaysTold as RustRelaysTold
import dev.kauneckas.swarmed.rust.generated.Side as RustSide
import dev.kauneckas.swarmed.rust.generated.Standing as RustStanding
import dev.kauneckas.swarmed.rust.generated.Unpaired as RustUnpaired
import dev.kauneckas.swarmed.rust.generated.Unreached as RustUnreached
import dev.kauneckas.swarmed.rust.generated.Way as RustWay
import dev.kauneckas.swarmed.rust.generated.Welcome as RustWelcome

/**
 * That each case of Rust's becomes the one of the app that means the same. The compiler sees that
 * none is forgotten, and cannot see that two were swapped.
 */
class ToldTest {
    @Test
    fun `why there is no key, no host and no code`() {
        everyCaseOf(
            BadKey.Length() to KeyRead.NotOne,
            BadKey.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }
        everyCaseOf(
            BadHost.Id() to HostRead.BadId,
            BadHost.Relay() to HostRead.BadRelay,
            BadHost.NoRelay() to HostRead.NoRelay,
            BadHost.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }
        everyCaseOf(
            BadCode.Newer() to CodeRead.Newer,
            BadCode.ForBrowser() to CodeRead.ForBrowser,
            BadCode.NotOne() to CodeRead.NotOne,
            BadCode.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }
        everyCaseOf<Broken, Broke>(Broken.Broke(PLACE) to Broke(PLACE)) { it.told() }
    }

    @Test
    fun `why the phone was not paired`() =
        everyCaseOf(
            PairException.Used() to PairFailed.Used,
            PairException.Expired() to PairFailed.Expired,
            PairException.Unanswered() to PairFailed.Unanswered,
            PairException.Refused() to PairFailed.Refused,
            PairException.Ended() to PairFailed.Ended,
            PairException.NotKnown() to PairFailed.NotKnown,
            PairException.VersionsDoNotFit(RustSide.HOST, "0.4.0") to
                PairFailed.VersionsDoNotFit(Side.Host, "0.4.0"),
            PairException.NotReached(RustUnreached.SILENT) to
                PairFailed.NotReached(Unreached.Silent),
            PairException.TryAgain() to PairFailed.TryAgain,
            PairException.Stopped() to PairFailed.Stopped,
            PairException.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }

    @Test
    fun `whether the phone is off the host's list`() {
        val unpaired =
            mapOf(
                RustUnpaired.OFF_THE_LIST to Unpaired.OffTheList,
                RustUnpaired.NOT_CONFIRMED to Unpaired.NotConfirmed,
            )
        assertEquals(unpaired, RustUnpaired.entries.associateWith { it.told() })
    }

    @Test
    fun `how a link stands`() =
        everyCaseOf(
            RustStanding.Reaching(null) to Standing.Reaching(null),
            RustStanding.Up(RustWelcome("0.4.0", listOf(2u, 1u), "ab"), RustWay.RELAY) to
                Standing.Up(Welcome("0.4.0", listOf(2u, 1u), "ab"), Way.Relay),
            RustStanding.Over(ReachError.NotPaired) to Standing.Over(ReachFailed.NotPaired),
            RustStanding.Stopped to Standing.Stopped,
            RustStanding.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }

    @Test
    fun `where a host is found from now on`() {
        val changed = RustRelaysTold.Changed(FoundElsewhere)
        everyCaseOf(
            changed to RelaysTold.Changed::class,
            RustRelaysTold.Broke(PLACE) to Broke::class,
        ) { it.told()::class }
        assertEquals(Broke(PLACE), RustRelaysTold.Broke(PLACE).told())
        val told = changed.told() as RelaysTold.Changed
        assertArrayEquals(FoundElsewhere.id(), told.host.id)
        assertEquals(FoundElsewhere.relays(), told.host.relays)
        assertFalse("$told", RELAY in "$told ${told.host}")
    }

    @Test
    fun `why a host was not reached`() {
        everyCaseOf(
            ReachError.NotPaired to ReachFailed.NotPaired,
            ReachError.TryAgain to ReachFailed.TryAgain,
            ReachError.VersionsDoNotFit(RustSide.APP, "0.4.0", listOf(3u, 2u)) to
                ReachFailed.VersionsDoNotFit(Side.App, "0.4.0", listOf(3u, 2u)),
            ReachError.NotReached(RustUnreached.PHONE) to ReachFailed.NotReached(Unreached.Phone),
        ) { it.told() }
        val last = RustStanding.Reaching(ReachError.TryAgain)
        assertEquals(Standing.Reaching(ReachFailed.TryAgain), last.told())
    }

    @Test
    fun `how a host fits, and which side has to be updated`() =
        everyCaseOf(
            RustFit.Fits to Fit.Fits,
            RustFit.Behind(RustSide.APP) to Fit.Behind(Side.App),
            RustFit.Apart(RustSide.HOST) to Fit.Apart(Side.Host),
            RustFit.Broke(PLACE) to Broke(PLACE),
        ) { it.told() }

    @Test
    fun `which side is older, how far the phone came, and which way a link goes`() {
        val sides = mapOf(RustSide.APP to Side.App, RustSide.HOST to Side.Host)
        assertEquals(sides, RustSide.entries.associateWith { it.told() })
        val unreached =
            mapOf(
                RustUnreached.PHONE to Unreached.Phone,
                RustUnreached.NO_RELAY to Unreached.NoRelay,
                RustUnreached.RELAY_REFUSES to Unreached.RelayRefuses,
                RustUnreached.NO_ANSWER to Unreached.NoAnswer,
                RustUnreached.REFUSED to Unreached.Refused,
                RustUnreached.SILENT to Unreached.Silent,
            )
        assertEquals(unreached, RustUnreached.entries.associateWith { it.told() })
    }

    @Test
    fun `why there is no answer`() {
        val refused = AskException.Refused(409u, WORDS)
        everyCaseOf(
            AskException.NotSent() to "NotSent",
            AskException.NoAnswer() to "NoAnswer",
            AskException.NotDone() to "NotDone",
            AskException.AnswerGone() to "AnswerGone",
            AskException.NotPaired() to "NotPaired",
            AskException.TooLarge() to "TooLarge",
            AskException.NotUnderstood() to "NotUnderstood",
            refused to "Refused(409)",
            AskException.Broke(PLACE) to "Broke(place=$PLACE)",
        ) { it.told().toString() }
        assertEquals(WORDS, (refused.told() as AskFailed.Refused).error)
    }

    @Test
    fun `what came of a press`() {
        val answer = RustAnswer(201u, mapOf("a" to "b"), byteArrayOf(1, 2))
        val done = RustCameOf.Done(answer)
        everyCaseOf(
            done to CameOf.Done::class,
            RustCameOf.NotDone to CameOf.NotDone::class,
            RustCameOf.AnswerGone to CameOf.AnswerGone::class,
            RustCameOf.AnotherRun to CameOf.AnotherRun::class,
        ) { it.told()::class }
        val told = (done.told() as CameOf.Done).answer
        assertEquals(201, told.status)
        assertEquals(mapOf("a" to "b"), told.headers)
        assertArrayEquals(byteArrayOf(1, 2), told.body)
    }

    @Test
    fun `why it is not known what came of a press`() {
        val refused = CameOfException.Refused(503u, WORDS)
        everyCaseOf(
            CameOfException.NotSent() to "NotSent",
            CameOfException.NoAnswer() to "NoAnswer",
            CameOfException.NotPaired() to "NotPaired",
            CameOfException.TooLarge() to "TooLarge",
            CameOfException.NotUnderstood() to "NotUnderstood",
            refused to "Refused(503)",
            CameOfException.Broke(PLACE) to "Broke(place=$PLACE)",
        ) { it.told().toString() }
        assertEquals(WORDS, (refused.told() as CameOf.Refused).error)
    }

    /** Checks what [told] makes of each case, and that there is no other case of [From]. */
    private inline fun <reified From : Any, To> everyCaseOf(
        vararg cases: Pair<From, To>,
        told: (From) -> To,
    ) {
        for ((from, to) in cases) assertEquals(to, told(from))
        val all = From::class.java.declaredClasses.filter { it.superclass == From::class.java }
        assertEquals(all.toSet(), cases.map { (from, _) -> from::class.java }.toSet())
    }

    /** A host of Rust's without Rust, which this test does not load. */
    private object FoundElsewhere : RustHost(NoHandle) {
        override fun id() = byteArrayOf(1, 2)

        override fun relays() = listOf(RELAY)
    }

    private companion object {
        const val RELAY = "https://relay.example/"
        const val PLACE = "kept.rs:88"
        const val WORDS = "The host's words for the user"
    }
}
