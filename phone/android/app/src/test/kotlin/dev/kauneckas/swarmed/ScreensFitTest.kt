package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.list.knowsNoHost
import dev.kauneckas.swarmed.list.listStates
import dev.kauneckas.swarmed.list.someMayList
import dev.kauneckas.swarmed.lock.LockScreen
import dev.kauneckas.swarmed.page.Sight
import dev.kauneckas.swarmed.pairing.Ending
import dev.kauneckas.swarmed.pairing.PairingScreen
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.share.Missed
import dev.kauneckas.swarmed.share.Said
import dev.kauneckas.swarmed.share.Share
import dev.kauneckas.swarmed.share.ShareScreen
import dev.kauneckas.swarmed.share.ShareShows
import dev.kauneckas.swarmed.share.Shares
import dev.kauneckas.swarmed.share.TakingScreen
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * What can be pressed is in sight at every size, and every word can be scrolled to: on a small phone,
 * on its side, and with the text at twice its size.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class ScreensFitTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    @Config(qualifiers = "w411dp-h891dp-port")
    fun `on a phone`() = assertFits(LARGE)

    @Test
    @Config(qualifiers = "w891dp-h411dp-land")
    fun `on its side`() = assertFits(LARGE)

    @Test
    @Config(qualifiers = "w320dp-h568dp-port")
    fun `on a small phone`() = assertFits(NORMAL, LARGE)

    /** Lower than the page of a small phone, as where everything on the screen is made larger. */
    @Test
    @Config(qualifiers = "w320dp-h428dp-port")
    fun `buttons that would take half of the page follow the words, which begin in sight`() {
        textAt(LARGE)
        compose.draw { steps.first { (words, _) -> words == "If you said yes" }.second.Drawn() }
        val page = compose.onRoot().fetchSemanticsNode().boundsInRoot
        assertTrue("the whole heading", compose.onNode(isHeading()).isWhole())
        val body = compose.onNodeWithText("No relay led to it", substring = true)
        val begins = body.fetchSemanticsNode().positionInRoot.y
        assertTrue("$begins of ${page.bottom}: two lines of it", page.bottom - begins > 96)

        val (first, second, last) = compose.buttons()
        assertTrue(first.fetchSemanticsNode().positionInRoot.y >= page.bottom)
        for (button in listOf(last, second, first)) {
            assertTrue(button.text(), button.performScrollTo().isWhole())
        }
    }

    /** A small phone of 568 dp, less what the system's bars take. */
    @Test
    @Config(qualifiers = "w320dp-h496dp-port")
    fun `buttons that leave the words enough room stay in sight, however long the words are`() {
        textAt(LARGE)
        compose.app.hosts.shown.value = Shown.Nobody
        compose.waitForIdle()
        compose.onNodeWithText("The host shows it", substring = true).assertIsNotDisplayed()
        compose.buttons().forEach { assertTrue(it.text(), it.isWhole()) }
    }

    @Test
    @Config(qualifiers = "w568dp-h320dp-land")
    fun `on a small phone on its side`() = assertFits(NORMAL, LARGE)

    @Test
    @Config(qualifiers = "w320dp-h568dp-port")
    fun `the number is on one line, and no smaller where the text is larger`() {
        val normal = sizeOf("4815", NORMAL)
        assertTrue("$normal", sizeOf("4815", LARGE) >= normal)
        // As long as a number can be. It has to fit, and may be smaller for it.
        assertTrue(sizeOf("4815162342481516", LARGE) > 0)
    }

    /** How high the line with the number is. */
    private fun sizeOf(
        number: String,
        scale: Float,
    ): Float {
        textAt(scale)
        compose.draw { Step.Number(number, "Studio").Drawn() }
        val laid = mutableListOf<TextLayoutResult>()
        compose
            .onNodeWithText(number)
            .assertIsDisplayed()
            .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(laid) }
        assertFalse(laid.single().hasVisualOverflow)
        assertEquals(1, laid.single().lineCount)
        return laid.single().getLineBottom(0) - laid.single().getLineTop(0)
    }

    private fun assertFits(vararg scales: Float) {
        for (scale in scales) {
            textAt(scale)
            assertAllInSight("the start", last = "The host shows it when it asks")
            for ((words, shown) in hosts) {
                compose.app.hosts.shown.value = shown
                assertAllInSight("a host", words)
            }
            // The longest words there are, with all three buttons.
            for ((words, host) in behindThePage) {
                compose.draw { host() }
                assertAllInSight("behind the page", words)
                assertAllInSight("behind the page", "Hosts that you unpaired may still list")
            }
            for ((words, step) in steps) {
                compose.draw { step.Drawn() }
                assertAllInSight("$step", words)
            }
            for ((words, says) in whileLocked) {
                compose.draw { LockScreen(says) {} }
                assertAllInSight("locked", words)
            }
            for ((words, shows) in ofShares) {
                compose.draw { ShareScreen(shows, compose.app.shares, WHY) }
                assertAllInSight("a share", words)
            }
            compose.draw { TakingScreen {} }
            assertAllInSight("a share comes", "That can take up to a minute")
            compose.app.hosts.shown.value = Shown.Nobody
            assertLineFits()
            assertListFits()
        }
    }

    /** On the first screen, which has the most below it. */
    private fun assertLineFits() {
        compose.activityRule.scenario.recreate()
        compose.runOnUiThread { compose.app.shares.comes(Shares.Came("Water", emptyList())) }
        compose.waitForIdle()
        compose.onNode(isHeading()).assertIsDisplayed()
        // Below the words in a short window, and above them in any other.
        val scrolls = hasAnyAncestor(hasScrollAction())
        for (words in listOf("Something was shared", "More")) {
            val line = compose.onNodeWithText(words, substring = true)
            if (scrolls.matches(line.fetchSemanticsNode())) line.performScrollTo()
            assertTrue(words, line.isWhole())
        }
        for (button in compose.buttons().filter { it.text() != "More" }) {
            assertTrue(button.text(), button.isWhole())
        }
        val last = compose.onNodeWithText("The host shows it when it asks", substring = true)
        last.performScrollTo().assertIsDisplayed()
        val shares = compose.app.shares
        compose.runOnUiThread {
            shares.waiting.value.first
                ?.let { shares.drops(it.number) }
        }
        compose.waitForIdle()
    }

    private fun assertListFits() {
        compose.activityRule.scenario.recreate()
        // On, it has the longest words.
        compose.runOnUiThread { compose.app.lock.turnOn() }
        for (state in listStates) {
            compose.runOnUiThread { state.begins(compose.app) }
            compose.waitForIdle()
            compose.onNode(isHeading()).performScrollTo().assertIsDisplayed()
            for (button in compose.buttons()) {
                val says = button.text()
                if (says !in state.actions) button.performScrollTo()
                assertTrue("${state.name}: $says", button.isWhole())
                button.assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(48.dp)
            }
            val said = compose.buttons().map { it.text() }
            assertEquals(state.name, emptyList<String>(), state.actions - said.toSet())
            state.switch?.let { (name, words) -> assertSwitchFits(name, words) }
            val last = compose.onNodeWithText(state.last, substring = true)
            last.performScrollTo().assertIsDisplayed()
        }
        compose.runOnUiThread { compose.app.knowsNoHost() }
    }

    /** With the largest text its row can be higher than the page: then it is read by scrolling. */
    private fun assertSwitchFits(
        name: String,
        says: String,
    ) {
        compose
            .onNode(isToggleable())
            .assertHeightIsAtLeast(48.dp)
            .assertWidthIsAtLeast(48.dp)
        val called = compose.onNodeWithText(name, useUnmergedTree = true)
        assertTrue(name, called.performScrollTo().isWhole())
        // Texts that only keep room for themselves are nowhere on the screen.
        val isThere = SemanticsMatcher("is there") { it.layoutInfo.isPlaced }
        val words = compose.onNode(hasText(says, substring = true) and isThere, true)
        words.performScrollTo().assertIsDisplayed()
    }

    private fun textAt(scale: Float) {
        RuntimeEnvironment.setFontScale(scale)
        compose.activityRule.scenario.recreate()
        compose.waitForIdle()
    }

    private fun assertAllInSight(
        screen: String,
        last: String,
    ) {
        compose.waitForIdle()
        // A host's page stays where the user scrolled it as its link changes.
        compose.onNode(isHeading()).performScrollTo().assertIsDisplayed()
        val buttons = compose.buttons()
        assertTrue(screen, buttons.isNotEmpty())
        for (button in buttons) {
            button.assertIsDisplayed().assertHeightIsAtLeast(48.dp)
            assertTrue("$screen: ${button.text()}", button.isWhole())
        }
        compose.onNodeWithText(last, substring = true).performScrollTo().assertIsDisplayed()
    }

    @Composable
    private fun Step.Drawn() = PairingScreen(this, compose.app.pairer, compose.app.list)

    private val hosts =
        listOf(
            "If that was a mistake" to
                on(Standing.Over(ReachFailed.NotPaired), Stands.NotPaired),
            "If that was a mistake" to
                on(Standing.Over(ReachFailed.NotPaired), Stands.AskedAnew),
            "Nothing was deleted" to
                on(Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.9.1", listOf(0u)))),
            "The app tries again by itself" to on(Broke("link.rs:12")),
            "Nothing was deleted" to Shown.KeyUnreadable(ScriptedHosts.host("Studio")),
        )

    private val behindThePage: List<Pair<String, @Composable () -> Unit>> =
        listOf(
            "The app connects by itself as soon" to { Behind(null, Network.None) },
            "update this app and the Swarmed there" to {
                Behind(ReachFailed.NotReached(Unreached.NoAnswer))
            },
            "The app tries again by itself" to {
                Behind(
                    ReachFailed.NotReached(Unreached.NoRelay),
                )
            },
        )

    @Composable
    private fun Behind(
        why: ReachFailed?,
        network: Network = Network.There(1),
    ) = HostScreen(
        shown = on(Standing.Reaching(why)),
        network = network,
        page = PageBehind(Sight(saysWhy = true)),
        mayList = someMayList,
        presses = Presses({}, {}, {}),
    )

    private val steps =
        listOf(
            "Pasting the code's text" to Step.WaitingForScanner,
            "A number to compare" to Step.Calling,
            "This phone waits" to Step.Number("4815", "Studio"),
            "If you said yes" to
                Step.Over(
                    Ending.NotPaired(PairFailed.NotReached(Unreached.NoAnswer), true),
                    again = {},
                ),
            "Only then make a new one" to Step.Over(Ending.KeyNotFound, {}, {}),
            "it may find the old key again" to
                Step.Over(Ending.KeyNotFound, {}, {}).apply { isAsking = true },
            "Take the code that" to Step.Over(Ending.BadCode.NotOne, null),
            "Blue" to Step.Naming(ScriptedHosts.host("Studio")),
        )

    /** The last words of each, with all that can be said of one. */
    private val ofShares =
        listOf(
            "This is about something" to ShareShows.Lost,
            "This is about something" to ShareShows.Over(Said(Said.Became.NotKept, OTHERS)),
            "This is about something" to ShareShows.Over(Said(Said.Became.Nothing, OTHERS)),
            "This is about something" to ShareShows.Over(Said(Said.Became.Kept, MISSED)),
            "keep the first" to ShareShows.Asks(share(1), share(2)),
            "If that was not you, drop it" to ShareShows.Waits(share(1)),
        )

    private fun share(number: Long) = Share(number, true, 20, MISSED, isAgain = true)

    /** The last words, and what Android said. */
    private val whileLocked =
        listOf(
            "the way you unlock this phone" to null,
            "Use screen lock instead" to "Too many attempts. Use screen lock instead.",
        )

    private fun on(
        standing: Standing,
        stands: Stands = Stands.Paired,
    ) = Shown.OnHost(ScriptedHosts.host("Studio", stands), MutableStateFlow(standing))

    private companion object {
        const val NORMAL = 1f
        const val LARGE = 2f
        const val WHY = "Pair this phone with a host first. Then you can choose where it goes."
        val MISSED = Missed(true, tooMany = 8, tooLarge = 8, unread = 8, hasOthers = true)
        val OTHERS = Missed(hasOthers = true)
    }
}
