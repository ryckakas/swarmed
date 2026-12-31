package dev.kauneckas.swarmed.list

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.PageBehind
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.lock.Answer
import dev.kauneckas.swarmed.lock.AppLock
import dev.kauneckas.swarmed.lock.AsksFor
import dev.kauneckas.swarmed.lock.ScriptedAsks
import dev.kauneckas.swarmed.lock.SwitchStands
import dev.kauneckas.swarmed.lock.SwitchStands.Says
import dev.kauneckas.swarmed.page.BESIDE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

/** The app's lock among the hosts: where its row is, and what the lock does as it is pressed. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class LockInListTest : ShowsHosts() {
    private val asks = ScriptedAsks()
    private val row get() = compose.onNode(isToggleable())
    private val gone = RemovedHost(attic.id, "Attic", HostColour.Green, isAsked = false)

    private val isOn get() =
        row.fetchSemanticsNode().config[SemanticsProperties.ToggleableState] == ToggleableState.On

    /** What the list has below the hosts, from the top to the bottom. */
    private fun belowTheHosts(): List<Float> =
        listOf(row, compose.onNodeWithText("Attic may still", substring = true))
            .map { it.fetchSemanticsNode().positionInRoot.y }

    private fun theLock(does: AppLock.() -> Unit) {
        compose.runOnUiThread { compose.app.lock.does() }
        compose.waitForIdle()
    }

    private fun presses() {
        row.performClick()
        compose.waitForIdle()
    }

    private fun answers(answer: Answer) {
        compose.runOnUiThread { asks.dialogs.last().answers(answer) }
        compose.waitForIdle()
    }

    /** The user is in the list, and a dialog of the lock's is answered by the test. */
    private fun opens() {
        hosts.knows(mac)
        shows(studio)
        draws(studio, "#ffffff")
        opensList()
        theLock { resumes(asks) }
    }

    @Test
    fun `a press turns it on at once, and off only with a proof`() {
        opens()
        assertEquals(false, isOn)
        presses()
        assertEquals(true, isOn)
        assertEquals("nothing is asked for that", 0, asks.dialogs.size)
        val noProof = listOf(Answer.Closed, Answer.Failed("Too many tries."), Answer.Failed(null))
        for (answer in noProof + Answer.Proven) {
            presses()
            assertEquals("while Android asks", true, isOn)
            answers(answer)
            assertEquals("$answer", answer != Answer.Proven, isOn)
        }
        assertEquals(List(noProof.size + 1) { AsksFor.TurningOff }, asks.dialogs.map { it.what })
        presses()
        assertEquals(true, isOn)
    }

    @Test
    fun `it stands between the hosts and those that were removed, and moves with none of these`() {
        opens()
        hosts.gone.value = listOf(gone)
        compose.waitForIdle()
        val (lock, removed) = belowTheHosts()
        assertTrue("below the hosts", lock > compose.places().maxOf { (top, high) -> top + high })
        assertTrue("above the removed", lock < removed)
        hosts.gone.value = listOf(gone.copy(isAsked = true))
        compose.waitForIdle()
        assertEquals(lock, row.fetchSemanticsNode().positionInRoot.y)
        hosts.gone.value = emptyList()
        compose.waitForIdle()
        assertEquals(lock, row.fetchSemanticsNode().positionInRoot.y)
    }

    @Test
    fun `nothing in the list moves whatever the lock does, on any phone and with any text`() {
        for (size in listOf("w320dp-h640dp-port", "w411dp-h891dp-port", "w568dp-h320dp-land")) {
            for (scale in listOf(1f, 1.3f, 1.8f, 2f)) {
                RuntimeEnvironment.setQualifiers("+$size")
                RuntimeEnvironment.setFontScale(scale)
                compose.activityRule.scenario.recreate()
                assertStays("$size, $scale")
            }
        }
    }

    private fun assertStays(where: String) {
        hosts.all.value = listOf(mac, studio)
        hosts.gone.value = listOf(gone)
        val app = compose.app
        val running = Running(app.hosts, app.pairer, app.pages, app.list, app.lock)
        compose.draw {
            val page = PageBehind(host = studio.id, newer = listOf("Photos in a message"))
            ListScreens(running, on(studio), Network.There(1), page)
        }

        fun places() =
            compose.places().map { it.first } + belowTheHosts() +
                compose
                    .onNodeWithText("a newer app would add", substring = true)
                    .fetchSemanticsNode()
                    .positionInRoot.y
        // A folder that has something in it is in the way of the file.
        val inTheWay = File(app.noBackupFilesDir, "lock$BESIDE")
        val states =
            listOf<Pair<SwitchStands, AppLock.() -> Unit>>(
                SwitchStands(isOn = true, Says.On) to { switch.turns(isOn = true) },
                SwitchStands(isOn = true, Says.CannotAsk) to { switch.asked(couldAsk = false) },
                SwitchStands(isOn = true, Says.NotKept) to {
                    check(File(inTheWay, "x").mkdirs())
                    switch.turns(isOn = false)
                },
                SwitchStands(isOn = false, Says.Off) to {
                    check(inTheWay.deleteRecursively())
                    switch.turns(isOn = false)
                },
                SwitchStands(isOn = false, Says.NoScreenLock) to { switch.hears(false) },
                SwitchStands(isOn = false, Says.Off) to { switch.hears(true) },
            )
        val before = places()
        for ((now, does) in states) {
            theLock(does)
            assertEquals(where, now, app.lock.switch.stands.value)
            assertEquals("$where, $now", before, places())
        }
    }
}
