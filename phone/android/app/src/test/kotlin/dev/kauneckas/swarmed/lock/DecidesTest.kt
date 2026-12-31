package dev.kauneckas.swarmed.lock

import org.junit.Assert.assertEquals
import org.junit.Test
import kotlin.time.Duration
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes

/** Whether the app is open, for all that can be known. */
class DecidesTest {
    private val nothing =
        Known(isOn = null, hasScreenLock = null, sinceOpen = null, key = null)

    /** Locked, on a phone with a screen lock that was not unlocked just now. */
    private val locked =
        Known(isOn = true, hasScreenLock = true, sinceOpen = null, key = KeySays.NotProven)

    private val longAgo = COUNTS_FOR + 1.milliseconds

    /** Everything that there can be, so that no test leaves one out. */
    private val every: List<Known> =
        listOf(true, false, null).flatMap { isOn ->
            listOf(true, false, null).flatMap { hasScreenLock ->
                listOf(null, Duration.ZERO, COUNTS_FOR, longAgo).flatMap { sinceOpen ->
                    (KeySays.entries + null).map { Known(isOn, hasScreenLock, sinceOpen, it) }
                }
            }
        }

    @Test
    fun `five minutes are what counts`() = assertEquals(5.minutes, COUNTS_FOR)

    @Test
    fun `it opens for one of four reasons, whatever else is known, and for no other`() {
        for (known in every) {
            val opens =
                known.isOn == false ||
                    known.hasScreenLock == false ||
                    known.sinceOpen in listOf(Duration.ZERO, COUNTS_FOR) ||
                    known.key == KeySays.Usable
            assertEquals("$known", opens, decide(known) == Decision.Open)
        }
    }

    @Test
    fun `it asks as soon as somebody has looked at the key, and not before`() {
        for (known in every.filter { decide(it) != Decision.Open }) {
            val expected = if (known.key == null) Decision.Looks else Decision.Asks
            assertEquals("$known", expected, decide(known))
        }
    }

    @Test
    fun `each reason is enough by itself`() {
        val reasons =
            listOf(
                locked.copy(isOn = false),
                locked.copy(hasScreenLock = false),
                locked.copy(sinceOpen = 1.minutes),
                locked.copy(key = KeySays.Usable),
                nothing.copy(isOn = false),
                nothing.copy(hasScreenLock = false),
                nothing.copy(sinceOpen = 1.minutes),
                nothing.copy(key = KeySays.Usable),
            )
        for (known in reasons) assertEquals("$known", Decision.Open, decide(known))
    }

    @Test
    fun `exactly five minutes is still open, and a moment more is not`() {
        assertEquals(Decision.Open, decide(locked.copy(sinceOpen = 5.minutes)))
        val later = 5.minutes + 1.milliseconds
        assertEquals(Decision.Asks, decide(locked.copy(sinceOpen = later)))
        assertEquals(Decision.Looks, decide(locked.copy(sinceOpen = later, key = null)))
        assertEquals(Decision.Asks, decide(locked.copy(sinceOpen = 300.days)))
    }

    @Test
    fun `a time that cannot be counts for nothing`() =
        assertEquals(Decision.Asks, decide(locked.copy(sinceOpen = (-1).milliseconds)))

    @Test
    fun `what nobody can tell counts as closed`() {
        assertEquals(Decision.Looks, decide(nothing))
        assertEquals(Decision.Asks, decide(nothing.copy(key = KeySays.CannotTell)))
        assertEquals(Decision.Asks, decide(locked.copy(isOn = null)))
        assertEquals(Decision.Asks, decide(locked.copy(hasScreenLock = null)))
        for (key in listOf(KeySays.NotProven, KeySays.MadeAnew, KeySays.CannotTell)) {
            assertEquals("$key", Decision.Asks, decide(locked.copy(key = key)))
        }
    }
}
