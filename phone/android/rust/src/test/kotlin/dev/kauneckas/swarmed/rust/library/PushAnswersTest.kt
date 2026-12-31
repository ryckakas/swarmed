package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.WaitingKind
import dev.kauneckas.swarmed.rust.generated.AskException
import dev.kauneckas.swarmed.rust.generated.PushException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import dev.kauneckas.swarmed.rust.generated.PushRegistration as RustPushRegistration
import dev.kauneckas.swarmed.rust.generated.PushStanding as RustPushStanding
import dev.kauneckas.swarmed.rust.generated.PushTried as RustPushTried
import dev.kauneckas.swarmed.rust.generated.Pushed as RustPushed
import dev.kauneckas.swarmed.rust.generated.Waiting as RustWaiting
import dev.kauneckas.swarmed.rust.generated.WaitingKind as RustWaitingKind

/** That what the app asks a host about notices, and what it hears, means the same on both sides. */
class PushAnswersTest {
    @Test
    fun `why a host did not do what it was asked`() {
        val refused = PushException.Asked(AskException.Refused(409u, WORDS))
        everyCaseOf(
            PushException.TooOld() to "TooOld",
            PushException.Unreadable() to "Asked(Broke(place=Kept.pushRegister))",
            refused to "Asked(Refused(409))",
        ) { it.told().toString() }
        val why = (refused.told() as PushFailed.Asked).why
        assertEquals(WORDS, (why as AskFailed.Refused).error)
    }

    @Test
    fun `how notices stand`() {
        val on = RustPushStanding(on = true, key = SIGNER, registered = false).told()
        assertEquals(listOf(true, SIGNER, false), listOf(on.on, on.key, on.registered))
        assertEquals("Stands(on=true, registered=false)", on.toString())
        val off = RustPushStanding(on = false, key = null, registered = true).told()
        assertEquals(listOf(false, true), listOf(off.on, off.registered))
        assertNull(off.key)
    }

    @Test
    fun `what came of a sample`() {
        val tried =
            mapOf(
                RustPushTried.SENT to PushTried.Sent,
                RustPushTried.GONE to PushTried.Gone,
                RustPushTried.NOT_REACHED to PushTried.NotReached,
                RustPushTried.UNKNOWN to PushTried.Unknown,
            )
        assertEquals(tried, RustPushTried.entries.associateWith { it.told() })
    }

    @Test
    fun `why a session waits, on the way there and back`() {
        val kinds =
            mapOf(
                RustWaitingKind.NEEDS_YOU to WaitingKind.NeedsYou,
                RustWaitingKind.FAILED to WaitingKind.Failed,
                RustWaitingKind.FINISHED to WaitingKind.Finished,
            )
        assertEquals(kinds, RustWaitingKind.entries.associateWith { it.told() })
        assertEquals(kinds, WaitingKind.entries.associateBy { it.asked() })
    }

    @Test
    fun `where the phone gets its pushes`() {
        val to = PushRegistration(ADDRESS, SIGNER, KEY, SECRET, setOf(WaitingKind.Failed))
        val off = listOf(RustWaitingKind.FAILED)
        assertEquals(RustPushRegistration(ADDRESS, SIGNER, KEY, SECRET, off), to.asked())
        assertEquals("PushRegistration", to.toString())
    }

    @Test
    fun `what a push says`() {
        val roses =
            RustWaiting(12, "Roses", "garden", "water", RustWaitingKind.FAILED, SINCE, quiet = true)
        val waits = RustPushed.Waits(7, listOf(roses), 3)
        everyCaseOf(
            waits to "Waits(1)",
            RustPushed.Sample to "Sample",
            // Until the app acts on it (#876).
            RustPushed.NotPaired to "Unknown",
            RustPushed.SomethingWaits to "SomethingWaits",
            RustPushed.Unknown to "Unknown",
        ) { it.told().toString() }

        val told = waits.told() as Pushed.Waits
        assertEquals(listOf(7L, 3L), listOf(told.number, told.more))
        val waiting = told.waits.single()
        assertEquals(Wait(12, WaitingKind.Failed, SINCE), waiting.wait)
        val names = listOf(waiting.title, waiting.repository, waiting.task)
        assertEquals(listOf("Roses", "garden", "water"), names)
        assertEquals(true, waiting.quiet)
        assertEquals("Waiting(${waiting.wait})", waiting.toString())
    }

    private companion object {
        const val WORDS = "The host's words for the user"
        const val ADDRESS = "https://push.example/a-phone"
        const val SIGNER = "the host's key"
        const val KEY = "the phone's key"
        const val SECRET = "the secret"
        const val SINCE = 1_798_279_200L
    }
}
