package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.lock.SwitchStands
import dev.kauneckas.swarmed.lock.SwitchStands.Says
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** The lock's row by itself: what it says, to the eye and by TalkBack, and what a press on it does. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class LockRowTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var stands by mutableStateOf(SwitchStands(isOn = true, Says.On))
    private var android by mutableStateOf(36)
    private val turned = mutableListOf<Boolean>()
    private val row get() = compose.onNode(isToggleable())

    private fun draws() = compose.draw { Column { LockRow(stands, { turned += it }, android) } }

    private fun shows(now: SwitchStands) {
        stands = now
        compose.waitForIdle()
    }

    /** All that there can be: a switch that is where it was says so on both sides. */
    private val all =
        listOf(
            SwitchStands(isOn = true, Says.On) to "Swarmed asks for your fingerprint, face or PIN",
            SwitchStands(isOn = false, Says.Off) to "Off. Anyone who holds this phone unlocked",
            SwitchStands(isOn = false, Says.NoScreenLock) to "This phone has no screen lock",
            SwitchStands(isOn = true, Says.NotKept) to "It was not kept.",
            SwitchStands(isOn = false, Says.NotKept) to "It was not kept.",
            SwitchStands(isOn = true, Says.CannotAsk) to "Android could not ask, so the lock",
        )

    @Test
    fun `TalkBack has it as one switch, with its name, what it says and how it stands`() {
        draws()
        assertEquals("nothing is left out", Says.entries.toSet(), all.map { it.first.says }.toSet())
        for ((now, words) in all) {
            shows(now)
            val said = row.fetchSemanticsNode().config
            assertEquals(Role.Switch, said[SemanticsProperties.Role])
            val state = if (now.isOn) ToggleableState.On else ToggleableState.Off
            assertEquals("$now", state, said[SemanticsProperties.ToggleableState])
            val (name, what) = said[SemanticsProperties.Text].map { it.text }
            assertEquals("App lock", name)
            assertEquals("$now: $what", words, what.take(words.length))
            assertEquals("of the others nothing", 2, said[SemanticsProperties.Text].size)
            compose.onNode(hasAnyAncestor(isToggleable())).assertDoesNotExist()
            assertEquals(now.says == Says.NoScreenLock, SemanticsProperties.Disabled in said)
        }
    }

    @Test
    fun `it is read out by itself only where a press came to nothing`() {
        draws()
        val toNothing = setOf(Says.NotKept, Says.CannotAsk)
        val aloud = SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)
        for ((now, _) in all) {
            shows(now)
            assertEquals("$now", now.says in toNothing, aloud.matches(row.fetchSemanticsNode()))
        }
    }

    @Test
    fun `a press anywhere on it asks for the other side, and it stays as it stands`() {
        draws()
        val places = listOf(Offset(0.02f, 0.1f), Offset(0.5f, 0.9f), Offset(0.95f, 0.2f))
        for ((now, _) in all) {
            shows(now)
            turned.clear()
            for (place in places) {
                row.performTouchInput {
                    down(Offset(width * place.x, height * place.y))
                    up()
                }
                compose.waitForIdle()
                val state = row.fetchSemanticsNode().config[SemanticsProperties.ToggleableState]
                assertEquals("$now", now.isOn, state == ToggleableState.On)
            }
            val canTurn = now.says != Says.NoScreenLock
            assertEquals("$now", if (canTurn) places.map { !now.isOn } else emptyList(), turned)
        }
    }

    /** From Android 13 on it has one sentence less to say. */
    @Test
    fun `it is as high whatever it says, on any phone and with any text`() {
        val heights = mutableSetOf<Int>()
        for (size in listOf("w320dp-h640dp-port", "w411dp-h891dp-port", "w568dp-h320dp-land")) {
            for (scale in listOf(1f, 1.3f, 1.8f, 2f)) {
                RuntimeEnvironment.setQualifiers("+$size")
                RuntimeEnvironment.setFontScale(scale)
                compose.activityRule.scenario.recreate()
                for (version in listOf(29, 32, 33, 36)) {
                    android = version
                    draws()
                    row.assertHeightIsAtLeast(48.dp)
                    val high =
                        all.map { (now, _) ->
                            shows(now)
                            row.fetchSemanticsNode().size.height
                        }
                    assertEquals("$size, $scale, $version: $high", 1, high.distinct().size)
                    heights += high.first()
                }
            }
        }
        assertFalse("the sizes made no difference", heights.size == 1)
    }
}
