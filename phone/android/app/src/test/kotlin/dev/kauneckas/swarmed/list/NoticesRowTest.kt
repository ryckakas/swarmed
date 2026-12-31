package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.notices.NoticesStand
import dev.kauneckas.swarmed.rust.WaitingKind
import dev.kauneckas.swarmed.text
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** The row of a host's notices by itself: what it says in every state, and what a press does. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class NoticesRowTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private var shows by mutableStateOf(NoticesRowShows(NoticesStand.Off))
    private var host by mutableStateOf("Studio")
    private val pressed = mutableListOf<String>()
    private val row get() = compose.onNode(isToggleable())

    private fun draws() =
        compose.draw {
            Column {
                NoticesRow(
                    host,
                    shows,
                    NoticesPresses({ pressed += "$it" }, { pressed += "try" }, {
                        pressed +=
                            "settings"
                    }),
                )
                Text("below")
            }
        }

    private fun shows(
        stand: NoticesStand?,
        came: NoticesCame? = null,
        wasPressed: Boolean = false,
    ) {
        shows = NoticesRowShows(stand, came, wasPressed = wasPressed)
        compose.waitForIdle()
    }

    private val on =
        "On. This phone tells you when a session on Studio waits, " +
            "also while the phone or this app is locked."
    private val all: Map<NoticesStand?, String> =
        mapOf(
            null to "Off. This phone does not tell you when a session on Studio waits.",
            NoticesStand.Off to "Off. This phone does not tell you when a session on Studio waits.",
            NoticesStand.BeingSetUp to "Setting up…",
            NoticesStand.On(emptySet()) to on,
            NoticesStand.On(setOf(WaitingKind.Finished)) to
                "$on Off in Android's settings: finished sessions.",
            NoticesStand.On(setOf(WaitingKind.Failed, WaitingKind.NeedsYou)) to
                "$on Off in Android's settings: sessions that need you, failed sessions.",
            NoticesStand.NoPermission to "Android does not let this app show notices.",
            NoticesStand.NoPlayServices to
                "Not possible on this phone: notices come through Google Play services, " +
                "which it does not have.",
            NoticesStand.HostTooOld to "Studio needs a newer Swarmed for this.",
            NoticesStand.OffOnHost to
                "Off on Studio. Turn it on there: Settings → Remote access → Phone app → " +
                "Notices on a locked phone.",
            NoticesStand.NotConnected to "This is set up when Studio next connects.",
            NoticesStand.GoogleNotReached to
                "Google's service does not answer. The app tries again when it next connects. " +
                "If this stays, see that Google Play services is turned on and up to date.",
            NoticesStand.HostAtFault to
                "Studio could not do this. Its list of paired phones says what is wrong.",
            NoticesStand.AppNotUnderstood to
                "Studio does not take what this app says. Look for a newer app.",
        )
    private val afterPress =
        mapOf(
            NoticesCame.NotKept to "It was not kept. Check that the phone has free storage.",
            NoticesCame.Taken to
                "Google has taken it. If nothing shows here in a minute, " +
                "look at this phone's battery settings for the app.",
            NoticesCame.SetUpAnew to "Set up anew. Press Try again.",
            NoticesCame.GoogleNotReached to "Studio did not reach Google. Try again later.",
            NoticesCame.TooSoon to "Wait ten seconds between two tries.",
            NoticesCame.HostAtFault to
                "Studio could not do this. Its list of paired phones says what is wrong.",
            NoticesCame.NotAsked to "Studio is not connected, so nothing was sent.",
            NoticesCame.NobodyKnows to
                "Studio did not say whether it sent one. Wait a minute, then try again.",
        )

    @Test
    fun `it is one switch to TalkBack, with its name, what it says and how it stands`() {
        draws()
        val kinds =
            all.keys
                .filterNotNull()
                .map { it.javaClass }
                .toSet()
        assertEquals("none is left out", NoticesStand::class.java.declaredClasses.toSet(), kinds)
        for ((stand, words) in all) {
            shows(stand)
            val said = row.fetchSemanticsNode().config
            assertEquals(Role.Switch, said[SemanticsProperties.Role])
            val isOn = stand != null && stand != NoticesStand.Off
            val state = if (isOn) ToggleableState.On else ToggleableState.Off
            assertEquals("$stand", state, said[SemanticsProperties.ToggleableState])
            val expected = listOf("Notices on a locked phone", words)
            assertEquals("$stand", expected, said[SemanticsProperties.Text].map { it.text })
            compose.onNode(hasAnyAncestor(isToggleable())).assertDoesNotExist()
            assertEquals("$stand", stand == null, SemanticsProperties.Disabled in said)
        }
    }

    @Test
    fun `what came of a press takes the place of the words, and the switch stays as it stands`() {
        draws()
        assertEquals("none is left out", NoticesCame.entries.toSet(), afterPress.keys)
        for ((came, words) in afterPress) {
            shows(NoticesStand.On(emptySet()), came)
            val said = row.fetchSemanticsNode().config
            assertEquals(words, said[SemanticsProperties.Text].last().text)
            assertEquals(ToggleableState.On, said[SemanticsProperties.ToggleableState])
        }
    }

    @Test
    fun `a host without a name is this host, at the beginning of a sentence and within one`() {
        host = ""
        draws()
        shows(NoticesStand.HostTooOld)
        compose.onNodeWithText("This host needs a newer Swarmed for this.").assertExists()
        shows(NoticesStand.NotConnected)
        compose.onNodeWithText("This is set up when this host next connects.").assertExists()
    }

    @Test
    fun `it is read out by itself only once the user has pressed something`() {
        draws()
        val aloud = SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)
        for (wasPressed in listOf(false, true)) {
            for (stand in all.keys) {
                shows(stand, wasPressed = wasPressed)
                assertEquals("$stand", wasPressed, aloud.matches(row.fetchSemanticsNode()))
            }
        }
    }

    @Test
    fun `a press asks for the other side, and the one button there is does what it says`() {
        draws()
        for (stand in all.keys) {
            pressed.clear()
            shows(stand)
            row.performClick()
            val buttons = compose.buttons()
            buttons.forEach { it.assertHeightIsAtLeast(48.dp).performClick() }
            val turns =
                when (stand) {
                    null -> emptyList()
                    NoticesStand.Off -> listOf("true")
                    else -> listOf("false")
                }
            val (names, does) =
                when (stand) {
                    is NoticesStand.On -> listOf("Try") to listOf("try")
                    NoticesStand.NoPermission -> listOf("Open settings") to listOf("settings")
                    else -> emptyList<String>() to emptyList()
                }
            assertEquals("$stand", names, buttons.map { it.text() })
            assertEquals("$stand", turns + does, pressed)
        }
    }

    /** Google and the host answer long after the press, and the user reads on below meanwhile. */
    @Test
    fun `nothing below it moves whatever it says, on any phone and with any text`() {
        val heights = mutableSetOf<Float>()
        for (size in listOf("w320dp-h640dp-port", "w411dp-h891dp-port", "w568dp-h320dp-land")) {
            for (scale in listOf(1f, 1.3f, 2f)) {
                RuntimeEnvironment.setQualifiers("+$size")
                RuntimeEnvironment.setFontScale(scale)
                compose.activityRule.scenario.recreate()
                draws()
                for (name in listOf(
                    "",
                    "Studio",
                    "A computer in the attic with a very long name",
                )) {
                    host = name
                    heights += height("$size, $scale, $name")
                }
            }
        }
        assertTrue("the sizes made no difference", heights.size > 3)
    }

    private fun height(where: String): Float {
        val stands = all.keys.map { it to null }
        val cames = afterPress.keys.map { NoticesStand.On(emptySet()) to it }
        val below =
            (stands + cames).map { (stand, came) ->
                shows(stand, came)
                compose
                    .onNodeWithText("below")
                    .fetchSemanticsNode()
                    .positionInRoot.y
            }
        assertEquals("$where: $below", 1, below.distinct().size)
        return below.first()
    }
}
