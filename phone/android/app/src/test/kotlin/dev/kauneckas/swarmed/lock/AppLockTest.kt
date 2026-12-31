package dev.kauneckas.swarmed.lock

import dev.kauneckas.swarmed.lock.LockStands.Asking
import dev.kauneckas.swarmed.lock.LockStands.Looking
import dev.kauneckas.swarmed.lock.LockStands.Open
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** Each way in and out of the app, and each thing that can become of Android's dialog. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class AppLockTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val file get() = File(temporary.root, "lock")
    private val tooLong = COUNTS_FOR + 1.milliseconds

    private fun locked(does: ScriptedLock.() -> Unit) =
        runTest {
            // So that no time of the clock is one that it could begin with.
            testScheduler.advanceTimeBy(100.hours)
            ScriptedLock(this, file).does()
        }

    private fun ScriptedLock.assertAsked(vararg whats: AsksFor) =
        assertEquals(whats.toList(), dialogs.map { it.what })

    // A start.

    @Test
    fun `a start is closed at once, and asks as soon as it is known that it has to`() =
        locked {
            assertEquals("before anybody comes", Looking, stands)
            beside.isHeldUp = true
            lock.comes()
            assertEquals("as comes returns", Looking, stands)
            lock.resumes(asks)
            assertAsked()
            beside.isHeldUp = false
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking)
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    @Test
    fun `it asks only where there is something to ask over`() =
        locked {
            lock.comes()
            assertEquals(Asking(), stands)
            assertAsked()
            lock.resumes(asks)
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `a phone that was just unlocked opens it, without a dialog`() =
        locked {
            key = KeySays.Usable
            comes()
            assertEquals(Open, stands)
            assertAsked()
        }

    @Test
    fun `it asks after whatever else the key says`() {
        for (says in KeySays.entries - KeySays.Usable) {
            locked {
                key = says
                comes()
                assertEquals("$says", Asking(), stands)
                assertAsked(AsksFor.Unlocking)
            }
        }
    }

    @Test
    fun `turned off it is open, and nobody looks at the key`() {
        SwitchFile(file).turns(isOn = false)
        locked {
            comes()
            assertEquals(Open, stands)
            isAway(6.minutes)
            lock.comes()
            assertEquals("at once from then on", Open, stands)
            assertEquals(0, looksAtKey)
            assertAsked()
        }
    }

    // Coming back.

    @Test
    fun `after five minutes at most it is as it was, and nobody looks at the key`() =
        locked {
            opens()
            val looks = looksAtKey
            for (time in listOf(1.seconds, 4.minutes, COUNTS_FOR)) {
                isAway(time)
                beside.isHeldUp = true
                lock.comes()
                assertEquals("$time", Open, stands)
                beside.isHeldUp = false
                lock.resumes(asks)
                assertEquals("$time", Open, stands)
            }
            assertEquals(looks, looksAtKey)
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `after more than that it is closed before anything is drawn, and asks`() =
        locked {
            opens()
            isAway(tooLong)
            beside.isHeldUp = true
            lock.comes()
            assertEquals(Looking, stands)
            beside.isHeldUp = false
            lock.resumes(asks)
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking, AsksFor.Unlocking)
        }

    @Test
    fun `it opens by itself if the phone was unlocked meanwhile`() =
        locked {
            opens()
            isAway(6.minutes)
            key = KeySays.Usable
            comes()
            assertEquals(Open, stands)
            assertAsked(AsksFor.Unlocking)
        }

    /** As beside another app on a screen that is split: it only loses and gets back the touches. */
    @Test
    fun `it never asks while it stays in front`() =
        locked {
            opens()
            passes(2.hours)
            lock.resumes(asks)
            assertEquals(Open, stands)
            isAway(4.minutes)
            comes()
            assertEquals("from when it left", Open, stands)
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `time that it was closed does not keep it open`() =
        locked {
            opens()
            isAway(6.minutes)
            comes()
            answers(Answer.Closed)
            isAway(1.minutes)
            comes()
            assertEquals(Asking(), stands)
            assertEquals("each visit asks", 3, dialogs.size)
        }

    @Test
    fun `one of two screens that goes takes nothing with it`() =
        locked {
            opens()
            lock.comes()
            lock.leaves()
            passes(1.hours)
            assertEquals(Open, stands)
            isAway(5.minutes)
            comes()
            assertEquals(Open, stands)
            isAway(tooLong)
            comes()
            assertEquals(Asking(), stands)
        }

    // In use.

    @Test
    fun `it is in use only in front and open, and nobody ever hears that it is while it is not`() =
        locked {
            opens()
            isAway(COUNTS_FOR)
            comes()
            isAway(tooLong)
            comes()
            assertFalse("it asks", lock.inUse.value)
            answers(Answer.Closed)
            lock.unlock()
            answers(Answer.Proven)
            leaves()
            val all = listOf(false, true, false, true, false, true, false)
            assertEquals(all, uses.map { (isInUse, _) -> isInUse })
            assertTrue("$uses", uses.all { (isInUse, stands) -> !isInUse || stands == Open })
        }

    @Test
    fun `it is in use as long as one of two screens is there`() =
        locked {
            opens()
            lock.comes()
            lock.leaves()
            assertTrue(lock.inUse.value)
            assertTrue(lock.isInFront.value)
            assertEquals("nobody hears of the second", 2, uses.size)
            lock.leaves()
            assertFalse(lock.inUse.value)
            assertFalse(lock.isInFront.value)
        }

    @Test
    fun `it is in front locked too, and nobody ever hears that it is in use but not in front`() =
        locked {
            val all = mutableListOf<Pair<Boolean, Boolean>>()
            val says = { all += lock.isInFront.value to lock.inUse.value }
            hears(lock.isInFront, says)
            hears(lock.inUse, says)
            all.clear()
            comes()
            assertEquals("as it asks", listOf(true to false), all)
            leaves()
            comes()
            answers(Answer.Proven)
            leaves()
            val inFrontAlone = listOf(true to false, false to false, true to false)
            val open = listOf(true to true, true to false, false to false)
            assertEquals(inFrontAlone + open, all)
            all.clear()
            comes()
            assertEquals("open at once", listOf(true to false, true to true), all)
        }

    @Test
    fun `a proof that comes while the app is behind has it in use only as it comes`() =
        locked {
            comes()
            leaves()
            answers(Answer.Proven)
            assertFalse(lock.inUse.value)
            lock.comes()
            assertTrue(lock.inUse.value)
        }

    // The look, which can take long.

    @Test
    fun `it asks after two seconds without an answer, and what comes later changes nothing`() =
        locked {
            beside.isHeldUp = true
            key = KeySays.Usable
            hasScreenLock = false
            comes()
            passes(2.seconds - 1.milliseconds)
            assertEquals(Looking, stands)
            assertAsked()
            passes(1.milliseconds)
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking)
            beside.isHeldUp = false
            assertEquals(Asking(), stands)
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    @Test
    fun `an answer that comes in the next visit is not taken for that one's`() =
        locked {
            beside.isHeldUp = true
            hasScreenLock = false
            comes()
            isAway(6.minutes)
            hasScreenLock = true
            comes()
            // The first one's, which ends only now.
            beside.goesOn()
            assertEquals(Looking, stands)
            beside.isHeldUp = false
            assertEquals(Asking(), stands)
        }

    @Test
    fun `nothing opens and nobody is asked after the app has left`() =
        locked {
            beside.isHeldUp = true
            comes()
            leaves()
            beside.isHeldUp = false
            passes(1.minutes)
            assertEquals(Looking, stands)
            assertAsked()
            comes()
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `where Android does not say whether there is a screen lock, the key does`() {
        locked {
            hasScreenLock = null
            comes()
            assertEquals(Asking(), stands)
        }
        locked {
            hasScreenLock = null
            key = KeySays.Usable
            comes()
            assertEquals(Open, stands)
        }
    }

    // What becomes of the dialog.

    @Test
    fun `after a cancel it stays closed, and only the button asks again`() =
        locked {
            comes()
            answers(Answer.Closed)
            assertEquals(Asking(), stands)
            lock.resumes(asks)
            passes(1.hours)
            assertAsked(AsksFor.Unlocking)
            lock.unlock()
            assertAsked(AsksFor.Unlocking, AsksFor.Unlocking)
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    @Test
    fun `it says why Android could not ask, until it is asked again`() =
        locked {
            comes()
            answers(Answer.Failed("Too many attempts."))
            assertEquals(Asking("Too many attempts."), stands)
            lock.resumes(asks)
            assertEquals(Asking("Too many attempts."), stands)
            assertAsked(AsksFor.Unlocking)
            lock.unlock()
            assertEquals(Asking(), stands)
            answers(Answer.Failed(null))
            assertEquals(Asking(), stands)
        }

    @Test
    fun `an answer that is there before the dialog neither loops nor is lost`() {
        locked {
            asks.atOnce = Answer.Failed("No hardware.")
            comes()
            assertEquals(Asking("No hardware."), stands)
            lock.unlock()
            assertEquals(Asking("No hardware."), stands)
            assertEquals(2, dialogs.size)
        }
        locked {
            asks.atOnce = Answer.Failed(null)
            comes()
            lock.resumes(asks)
            passes(1.hours)
            assertEquals("the screen with its button", Asking(), stands)
            assertAsked(AsksFor.Unlocking)
        }
        locked {
            asks.atOnce = Answer.Proven
            comes()
            assertEquals(Open, stands)
        }
    }

    @Test
    fun `where Android never answers the button ends the dialog and opens another`() =
        locked {
            comes()
            passes(1.hours)
            lock.unlock()
            val (first, second) = dialogs
            assertTrue(first.wasEnded)
            assertFalse(second.wasEnded)
            first.answers(Answer.Failed("too late"))
            assertEquals("nobody listens to the first", Asking(), stands)
            first.answers(Answer.Proven)
            assertEquals(Asking(), stands)
            second.answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    /** It looks at the phone once more then. What it finds, or cannot find out, opens nothing. */
    @Test
    fun `where Android could not ask it stays closed until there is a proof`() {
        for (says in KeySays.entries - KeySays.Usable) {
            for (hasOne in listOf(true, null)) {
                locked {
                    key = says
                    hasScreenLock = hasOne
                    comes()
                    // As by an unlock that Android counts only now.
                    key = KeySays.Usable
                    answers(Answer.Failed(null))
                    passes(AppLock.LONGEST_LOOK * 2)
                    assertEquals("$says, $hasOne", Asking(), stands)
                    assertFalse("$says, $hasOne", lock.inUse.value)
                    assertEquals("it did look", 2, looksForScreenLock)
                    assertAsked(AsksFor.Unlocking)
                    lock.unlock()
                    answers(Answer.Proven)
                    assertTrue("$says, $hasOne", lock.inUse.value)
                }
            }
        }
    }

    /** As one whose opening went wrong only after Android had shown it. */
    @Test
    fun `a dialog that has failed is heard no more`() =
        locked {
            comes()
            answers(Answer.Failed(null))
            answers(Answer.Proven)
            assertEquals(Asking(), stands)
            lock.unlock()
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    /** Taken away in the phone's settings beside the app, so that the app never left. */
    @Test
    fun `where there is no screen lock any more a dialog that fails opens it`() =
        locked {
            comes()
            hasScreenLock = false
            answers(Answer.Failed("No PIN is set."))
            assertEquals(Open, stands)
        }

    // Android's own screen over the app, behind which that stops.

    @Test
    fun `a proof that comes before the app is back opens it as it comes`() =
        locked {
            comes()
            leaves()
            passes(1.minutes)
            answers(Answer.Proven)
            beside.isHeldUp = true
            lock.comes()
            assertEquals(Open, stands)
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `a proof that comes after the app is back opens it too`() =
        locked {
            comes()
            isAway(1.minutes)
            comes()
            assertEquals("it is no new visit", 1, dialogs.size)
            assertEquals(Asking(), stands)
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    @Test
    fun `after a cancel there it does not ask by itself again`() {
        locked {
            comes()
            leaves()
            answers(Answer.Closed)
            comes()
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking)
        }
        locked {
            comes()
            isAway(COUNTS_FOR)
            comes()
            answers(Answer.Closed)
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking)
        }
    }

    /** Android can make the activity anew behind its own screen, and nobody hears the answer then. */
    @Test
    fun `the key opens it where an answer was lost`() =
        locked {
            comes()
            isAway(1.minutes)
            key = KeySays.Usable
            comes()
            assertEquals(Open, stands)
            assertTrue("that dialog is over", dialogs.single().wasEnded)
        }

    @Test
    fun `an answer that comes after more than five minutes counts for nothing`() =
        locked {
            comes()
            isAway(tooLong)
            answers(Answer.Proven)
            comes()
            assertEquals(Asking(), stands)
            assertAsked(AsksFor.Unlocking, AsksFor.Unlocking)
        }

    @Test
    fun `back after more than five minutes it asks anew, and hears the first no more`() =
        locked {
            comes()
            isAway(tooLong)
            comes()
            val (first, second) = dialogs
            assertTrue(first.wasEnded)
            first.answers(Answer.Proven)
            assertEquals(Asking(), stands)
            second.answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    @Test
    fun `a proof counts for five minutes, also where the app was away for longer`() {
        locked {
            comes()
            isAway(4.minutes)
            answers(Answer.Proven)
            passes(4.minutes)
            comes()
            assertEquals(Open, stands)
        }
        locked {
            comes()
            isAway(4.minutes)
            answers(Answer.Proven)
            passes(tooLong)
            comes()
            assertEquals(Asking(), stands)
        }
    }

    /** By then the new key may be usable, by an unlock from before the old one was lost. */
    @Test
    fun `a key that was made anew does not open it within the same visit`() =
        locked {
            key = KeySays.MadeAnew
            comes()
            isAway(1.minutes)
            key = KeySays.Usable
            comes()
            assertEquals(Asking(), stands)
            answers(Answer.Proven)
            assertEquals(Open, stands)
        }

    // Off and on.

    private fun isOnAtTheNextStart() = SwitchFile(file).read().isOn

    @Test
    fun `to turn it off it asks, also where the phone was just unlocked`() =
        locked {
            key = KeySays.Usable
            comes()
            lock.turnOff()
            assertAsked(AsksFor.TurningOff)
            assertTrue(isOnAtTheNextStart())
            answers(Answer.Proven)
            assertFalse(isOnAtTheNextStart())
            assertFalse(lock.switch.stands.value.isOn)
            isAway(6.minutes)
            key = KeySays.NotProven
            comes()
            assertEquals(Open, stands)
        }

    @Test
    fun `without a proof it stays on, and the app open`() {
        val others = listOf(Answer.Closed, Answer.Failed(null), Answer.Failed("No hardware."))
        for (answer in others) {
            locked {
                opens()
                lock.turnOff()
                answers(answer)
                assertTrue("$answer", isOnAtTheNextStart())
                assertTrue("$answer", lock.switch.stands.value.isOn)
                assertEquals("$answer", Open, stands)
            }
        }
    }

    @Test
    fun `who comes back within five minutes can still turn it off`() {
        locked {
            opens()
            lock.turnOff()
            isAway(4.minutes)
            comes()
            assertEquals(Open, stands)
            assertFalse(dialogs.last().wasEnded)
            answers(Answer.Proven)
            assertFalse(isOnAtTheNextStart())
        }
        SwitchFile(file).turns(isOn = true)
        locked {
            opens()
            lock.turnOff()
            isAway(4.minutes)
            answers(Answer.Proven)
            comes()
            assertFalse(isOnAtTheNextStart())
        }
    }

    @Test
    fun `nobody turns it off with an answer from more than five minutes ago`() {
        locked {
            opens()
            lock.turnOff()
            isAway(tooLong)
            answers(Answer.Proven)
            comes()
            assertTrue(isOnAtTheNextStart())
            assertEquals(Asking(), stands)
        }
        locked {
            opens()
            lock.turnOff()
            isAway(tooLong)
            comes()
            val old = dialogs[1]
            assertTrue(old.wasEnded)
            old.answers(Answer.Proven)
            assertTrue(isOnAtTheNextStart())
            assertEquals(Asking(), stands)
        }
    }

    @Test
    fun `nobody turns it off while it is locked`() =
        locked {
            comes()
            answers(Answer.Closed)
            lock.turnOff()
            assertAsked(AsksFor.Unlocking)
        }

    @Test
    fun `it is turned on without a question, and asks from the next visit on`() {
        SwitchFile(file).turns(isOn = false)
        locked {
            comes()
            lock.turnOn()
            assertAsked()
            assertTrue(isOnAtTheNextStart())
            assertEquals(Open, stands)
            isAway(6.minutes)
            comes()
            assertEquals(Asking(), stands)
        }
    }
}
