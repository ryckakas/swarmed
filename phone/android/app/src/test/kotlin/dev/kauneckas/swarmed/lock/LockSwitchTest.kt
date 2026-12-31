package dev.kauneckas.swarmed.lock

import dev.kauneckas.swarmed.lock.SwitchStands.Says
import dev.kauneckas.swarmed.page.BESIDE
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
import kotlin.time.Duration.Companion.minutes

/** What the user is shown of the lock's switch, and whether the recent apps show the app. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class LockSwitchTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val file get() = File(temporary.root, "lock")
    private val on = SwitchStands(isOn = true, Says.On)
    private val off = SwitchStands(isOn = false, Says.Off)
    private val without = SwitchStands(isOn = false, Says.NoScreenLock)
    private val cannotAsk = SwitchStands(isOn = true, Says.CannotAsk)
    private val notKept = SwitchStands(isOn = true, Says.NotKept)

    private val ScriptedLock.row get() = lock.switch.stands.value
    private val ScriptedLock.waits get() = lock.switch.saysNoScreenLock.value
    private val ScriptedLock.hides get() = lock.switch.hidesPicture.value

    private fun started(does: ScriptedLock.() -> Unit) = runTest { ScriptedLock(this, file).does() }

    private fun ScriptedLock.returns(after: Int = 6) {
        isAway(after.minutes)
        comes()
    }

    @Test
    fun `until the file is read it counts as on, and the picture is hidden`() {
        SwitchFile(file).turns(isOn = false)
        started {
            assertEquals(on, row)
            assertTrue(hides)
            beside.isHeldUp = true
            comes()
            assertEquals(on, row)
            assertTrue(hides)
            beside.isHeldUp = false
            assertEquals(off, row)
            assertFalse(hides)
        }
    }

    @Test
    fun `the picture is hidden for as long as the lock is on`() =
        started {
            opens()
            assertTrue(hides)
            lock.turnOff()
            assertTrue("not before the proof", hides)
            answers(Answer.Proven)
            assertEquals(off, row)
            assertFalse(hides)
            lock.turnOn()
            assertEquals(on, row)
            assertTrue(hides)
        }

    @Test
    fun `without a screen lock there is nothing to switch and nothing to hide`() {
        for (isOn in listOf(true, false)) {
            SwitchFile(file).turns(isOn)
            started {
                hasScreenLock = false
                comes()
                assertEquals(LockStands.Open, stands)
                assertEquals(without, row)
                assertFalse(hides)
                hasScreenLock = true
                returns()
                assertEquals(if (isOn) on else off, row)
                assertEquals(isOn, hides)
            }
        }
    }

    /** It is looked for in each visit, also in one for which the app is still open. */
    @Test
    fun `what was said last stays until there is something else to say`() =
        started {
            hasScreenLock = false
            comes()
            isAway(1.minutes)
            beside.isHeldUp = true
            hasScreenLock = true
            comes()
            assertEquals(without, row)
            assertTrue(waits)
            beside.isHeldUp = false
            assertEquals(on, row)
            assertFalse(waits)
            hasScreenLock = null
            returns()
            assertEquals(on, row)
        }

    @Test
    fun `the user reads once that there is no screen lock, until there was one again`() {
        started {
            hasScreenLock = false
            comes()
            assertTrue(waits)
            returns()
            assertTrue("nobody has pressed OK", waits)
            lock.switch.knowsNoScreenLock()
            assertFalse(waits)
            returns()
            assertFalse(waits)
        }
        started {
            hasScreenLock = false
            comes()
            assertFalse("the next start knows it", waits)
            hasScreenLock = true
            returns()
        }
        started {
            hasScreenLock = false
            comes()
            assertTrue("it went once more", waits)
        }
    }

    @Test
    fun `whoever turned the lock off is told nothing more above the page`() {
        SwitchFile(file).turns(isOn = false)
        started {
            hasScreenLock = false
            comes()
            assertFalse(waits)
        }
    }

    @Test
    fun `OK counts at once, also where the disk is slow or takes nothing`() =
        started {
            hasScreenLock = false
            comes()
            beside.isHeldUp = true
            lock.switch.knowsNoScreenLock()
            assertFalse(waits)
            File(file.path + BESIDE + "/in the way").mkdirs()
            beside.isHeldUp = false
            returns()
            assertFalse(waits)
            assertEquals("the row is of the switch alone", without, row)
        }

    @Test
    fun `where the disk takes nothing the switch stays where it was, and says so`() {
        val inTheWay = File(file.path + BESIDE)
        started {
            opens()
            File(inTheWay, "x").mkdirs()
            lock.turnOff()
            answers(Answer.Proven)
            assertEquals(notKept, row)
            assertTrue(hides)
            inTheWay.deleteRecursively()
            lock.turnOff()
            answers(Answer.Proven)
            assertEquals(off, row)

            File(inTheWay, "x").mkdirs()
            lock.turnOn()
            assertEquals(SwitchStands(isOn = false, Says.NotKept), row)
            assertFalse(hides)
            returns()
            assertEquals("as the file has it", LockStands.Open, stands)
        }
    }

    @Test
    fun `where Android could not ask it stays on and says so, until the next press or visit`() =
        started {
            comes()
            answers(Answer.Failed("Too many attempts."))
            assertEquals("the lock's own screen says that", on, row)
            lock.unlock()
            answers(Answer.Proven)
            for (ends in listOf({ lock.turnOff() }, { returns(after = 1) }, { returns() })) {
                lock.turnOff()
                answers(Answer.Failed(null))
                assertEquals(cannotAsk, row)
                assertTrue(hides)
                ends()
                assertEquals(on, row)
            }
        }

    @Test
    fun `it does not say so of a dialog that was closed`() =
        started {
            opens()
            lock.turnOff()
            answers(Answer.Closed)
            assertEquals(on, row)
        }

    @Test
    fun `a press that was not kept goes before that, and no screen lock before both`() {
        val inTheWay = File(file.path + BESIDE)
        started {
            opens()
            File(inTheWay, "x").mkdirs()
            lock.turnOff()
            answers(Answer.Proven)
            lock.turnOff()
            answers(Answer.Failed("Too many attempts."))
            assertEquals(notKept, row)
            hasScreenLock = false
            lock.turnOff()
            answers(Answer.Failed("No PIN is set."))
            assertEquals(without, row)
        }
    }

    /** The app asks by then, and does not open by itself at some moment. The next press does it. */
    @Test
    fun `a file that is read only after the app gave up waiting for it counts all the same`() {
        SwitchFile(file).turns(isOn = false)
        started {
            beside.isHeldUp = true
            comes()
            passes(AppLock.LONGEST_LOOK)
            assertEquals(LockStands.Asking(), stands)
            assertEquals(on, row)
            beside.isHeldUp = false
            assertEquals(off, row)
            assertFalse(hides)
            assertEquals("not by itself", LockStands.Asking(), stands)
            answers(Answer.Closed)
            assertEquals(LockStands.Open, stands)
        }
    }

    @Test
    fun `what was pressed while the file was still being read is newer than what it says`() =
        started {
            beside.isHeldUp = true
            comes()
            passes(AppLock.LONGEST_LOOK)
            answers(Answer.Proven)
            lock.turnOff()
            answers(Answer.Proven)
            beside.lastGoesOn()
            assertEquals(off, row)
            // As the slow one had read it before the press.
            SwitchFile(file).turns(isOn = true)
            beside.isHeldUp = false
            assertEquals(off, row)
        }

    @Test
    fun `the last press counts, however slow the disk is`() {
        SwitchFile(file).turns(isOn = false)
        started {
            comes()
            beside.isHeldUp = true
            lock.turnOn()
            assertEquals("not before it is kept", off, row)
            lock.turnOff()
            answers(Answer.Proven)
            beside.isHeldUp = false
            assertEquals(off, row)
            assertFalse(SwitchFile(file).read().isOn)
        }
    }
}
