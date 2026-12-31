package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.text.TextLayoutResult
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.list.listStates
import dev.kauneckas.swarmed.list.someMayList
import dev.kauneckas.swarmed.lock.LockScreen
import dev.kauneckas.swarmed.notices.NoticesStand
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageStands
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
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import dev.kauneckas.swarmed.share.BelowShareLine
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
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ErrorCollector
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.days

/**
 * That every screen says what it is about before anybody scrolls, on a phone of 320 by 568 dp with
 * the text at twice its size: the whole heading and the first line under it are in sight, and so is
 * everything that can be pressed. The system's bars take 72 of its height.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w320dp-h496dp-port")
class SmallPhoneTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    /** So that one run says of every screen that has too little room. */
    @get:Rule
    val failed = ErrorCollector()

    @Before
    fun twiceTheSize() {
        RuntimeEnvironment.setFontScale(2f)
        compose.activityRule.scenario.recreate()
    }

    @Test
    fun `every step of a pairing`() {
        val paired = Step.Naming(ScriptedHosts.host("Studio"))
        val number = Step.Number("4815", "Studio")
        for (step in listOf(Step.Start, Step.WaitingForScanner, Step.Calling, number, paired)) {
            assertBegins("$step") { PairingScreen(step, compose.app.pairer, compose.app.list) }
        }
    }

    @Test
    fun `every ending of a pairing`() {
        val again = suspend {}
        for ((ending, triesAgain) in endings) {
            val step = Step.Over(ending, again.takeIf { triesAgain })
            assertBegins("$ending") { PairingScreen(step, compose.app.pairer, compose.app.list) }
        }
    }

    @Test
    fun `the question whether to make a new key`() {
        val step = Step.Over(Ending.KeyNotFound, {}, {}).apply { isAsking = true }
        assertBegins("a new key") { PairingScreen(step, compose.app.pairer, compose.app.list) }
    }

    @Test
    fun `the lock`() {
        for (says in listOf(null, "Too many attempts. Use screen lock instead.")) {
            assertBegins("locked, $says") { LockScreen(says) {} }
        }
    }

    @Test
    fun `all that is said and asked about a share`() {
        val missed = Missed(hasLongText = true, tooMany = 8, tooLarge = 8, unread = 8)
        val share = Share(1, true, 20, missed, isAgain = true)
        val said =
            listOf(Said.NotKept, Said.Nothing(Missed()), Said.Nothing(missed), Said.NotAll(missed))
        val all =
            said.map { ShareShows.Over(it) } +
                listOf(ShareShows.Lost, ShareShows.Asks(share, share), ShareShows.Waits(share))
        for (shows in all) {
            assertBegins("$shows") { ShareScreen(shows, compose.app.shares, why = "Because.") }
        }
        assertBegins("one that comes") { TakingScreen {} }
    }

    /** The line on it follows the words here, and takes no room from where they begin. */
    @Test
    fun `the first screen while a share waits`() {
        compose.runOnUiThread { compose.app.shares.comes(Shares.Came("Water", emptyList())) }
        compose.draw {
            BelowShareLine(compose.app.shares) {
                PairingScreen(Step.Start, compose.app.pairer, compose.app.list)
            }
        }
        assertInSight("a share waits") { it != "More" }
        val line = compose.onNodeWithText("Something was shared", substring = true)
        line.assertIsNotDisplayed()
        line.performScrollTo().assertIsDisplayed()
    }

    @Test
    fun `every state of a host`() {
        for (standing in standings) {
            assertBegins("$standing") {
                Drawn(standing, page = PageBehind(Sight(saysWhy = true)))
            }
        }
        val shown = Shown.KeyUnreadable(ScriptedHosts.host("Studio"))
        assertBegins("no key") { KeyUnreadableScreen(shown, someMayList, Presses({}, {}, {})) }
    }

    @Test
    fun `every state of the network`() {
        val sight = Sight(saysWhy = true)
        for (network in listOf(Network.None, Network.There(1, wantsSignIn = true))) {
            assertBegins("$network") {
                Drawn(Standing.Reaching(null), network, PageBehind(sight))
            }
        }
    }

    @Test
    fun `every way in which a host's page does not come`() {
        val misfits = listOf(Misfit.None, Misfit.Unreadable, Misfit.Old(99), Misfit.Lacks(999))
        val unfit = misfits.map(PageStands::Unfit)
        for (stands in unfit + PageStands.Not.entries + PageStands.Comes) {
            for (ui in listOf(null, "a".repeat(64))) {
                val up = Standing.Up(Welcome("0.9.1", listOf(1u), ui), Way.Relay)
                assertBegins("$stands") { Drawn(up, page = PageBehind(stands = stands)) }
            }
        }
    }

    @Composable
    private fun Drawn(
        standing: Standing?,
        network: Network = Network.There(1),
        page: PageBehind,
    ) {
        val answered = MutableStateFlow<Long?>(1_000.days.inWholeMilliseconds)
        val host = ScriptedHosts.host("Studio")
        val shown = Shown.OnHost(host, MutableStateFlow(standing), answered = answered)
        HostScreen(shown, network, page, someMayList, Presses({}, {}, {}))
    }

    @Test
    fun `the versions are the end of the words`() {
        compose.draw { PairingScreen(Step.Start, compose.app.pairer, compose.app.list) }
        val version = compose.onNodeWithText("App 0.4.40+0123abcd")
        version.assertIsNotDisplayed().performScrollTo().assertIsDisplayed()
        val last = compose.onNodeWithText("The host shows it when it asks", substring = true)
        val under = version.fetchSemanticsNode().positionInRoot.y
        assertTrue(under > last.fetchSemanticsNode().positionInRoot.y)
    }

    @Test
    fun `every screen that there is because the phone knows several hosts`() {
        for (state in listStates) {
            compose.runOnUiThread { state.begins(compose.app) }
            compose.waitForIdle()
            assertInSight(state.name) { it in state.actions }
        }
    }

    @Test
    fun `the lock's row can be reached and pressed, however much it has to say`() {
        val switch = compose.app.lock.switch
        compose.runOnUiThread {
            stateWith("App lock").begins(compose.app)
            switch.turns(isOn = false)
        }
        compose.waitForIdle()
        assertFalse(switch.stands.value.isOn)
        compose
            .onNodeWithText("App lock", useUnmergedTree = true)
            .performScrollTo()
            .assertIsDisplayed()
            .performClick()
        compose.waitForIdle()
        assertTrue(switch.stands.value.isOn)
    }

    @Test
    fun `the row of a host's notices can be reached and pressed, and so can its button`() {
        val name = "Notices on a locked phone"
        compose.runOnUiThread { stateWith(name).begins(compose.app) }
        compose.waitForIdle()
        val its = compose.app.now.notices
        val shown = checkNotNull(compose.app.list.one.value).host.id
        val tries = compose.onNodeWithText("Try").performScrollTo()
        assertTrue(tries.assertIsDisplayed().isWhole())
        compose
            .onNodeWithText(name, useUnmergedTree = true)
            .performScrollTo()
            .assertIsDisplayed()
            .performClick()
        compose.waitForIdle()
        assertEquals(NoticesStand.Off, its.standsNow(shown))
    }

    private fun stateWith(switch: String) = listStates.single { it.switch?.first == switch }

    private fun assertBegins(
        screen: String,
        page: @Composable () -> Unit,
    ) {
        compose.draw(page)
        assertInSight(screen) { true }
    }

    /** With which of the buttons are [actions], and not among the words. */
    private fun assertInSight(
        screen: String,
        actions: (String) -> Boolean,
    ) {
        val heading = compose.onNode(isHeading(), useUnmergedTree = true).fetchSemanticsNode()
        val under = texts().first { it.positionInRoot.y > heading.positionInRoot.y }
        val whole = heading.linesInSight() == heading.lines().lineCount
        val outOfSight =
            listOfNotNull(
                "the whole heading".takeUnless { whole },
                "a line under it".takeUnless { under.linesInSight() > 0 },
            ) +
                compose
                    .buttons()
                    .filterNot { it.isWhole() }
                    .map { it.text() }
                    .filter(actions)
        val name = "$screen, ${heading.text()}: out of sight"
        failed.checkSucceeds { assertEquals(name, emptyList<String>(), outOfSight) }
    }

    /** What there is to read, from the top to the bottom. */
    private fun texts(): List<SemanticsNode> =
        compose
            .onAllNodes(
                SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult),
                useUnmergedTree = true,
            ).fetchSemanticsNodes()
            .filter { it.text().isNotEmpty() }
            .sortedBy { it.positionInRoot.y }

    private fun SemanticsNode.text(): String =
        config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString { it.text }

    private fun SemanticsNode.lines(): TextLayoutResult {
        val laid = mutableListOf<TextLayoutResult>()
        config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
        return laid.single()
    }

    /** How many whole lines of it can be seen from its top on. */
    private fun SemanticsNode.linesInSight(): Int {
        val seen = boundsInRoot
        if (seen.top > positionInRoot.y) return 0
        val lines = lines()
        return (0 until lines.lineCount).count { lines.getLineBottom(it) <= seen.height }
    }

    /** With whether the same code may be tried again. */
    private val endings: List<Pair<Ending, Boolean>> =
        failures.flatMap { why ->
            listOf(false, true)
                .map { Ending.NotPaired(why, afterNumber = it) }
                .map { it to it.leavesTheCode }
        } +
            listOf(Ending.KeyNotKept, Ending.KeyNotFound, Ending.YesNotKept).map { it to true } +
            Ending.BadCode.entries.map { it to false } +
            Ending.NothingPasted.entries.map { it to false } +
            listOf(
                Ending.NoScan.DidNotCome,
                Ending.NoScan.NoPlayServices,
                Ending.NoScan.NoCamera,
                Ending.NoScan.Failed(8),
            ).map { it to false }

    private companion object {
        val failures: List<PairFailed> =
            listOf(
                PairFailed.Used,
                PairFailed.Expired,
                PairFailed.Unanswered,
                PairFailed.Refused,
                PairFailed.Ended,
                PairFailed.NotKnown,
                PairFailed.TryAgain,
                PairFailed.Stopped,
                Broke("pair.rs:12"),
            ) +
                Side.entries.map { PairFailed.VersionsDoNotFit(it, "0.9.1") } +
                Unreached.entries.map { PairFailed.NotReached(it) }

        val standings: List<Standing?> =
            listOf(null, Standing.Reaching(null), Standing.Stopped, Broke("link.rs:12")) +
                Way.entries.map { Standing.Up(Welcome("0.9.1", listOf(1u), ui = null), it) } +
                Unreached.entries.map { Standing.Reaching(ReachFailed.NotReached(it)) } +
                Side.entries.map {
                    Standing.Over(
                        ReachFailed.VersionsDoNotFit(it, "0.9.1", listOf(9u)),
                    )
                } +
                listOf(ReachFailed.NotPaired, ReachFailed.TryAgain).map { Standing.Over(it) }
    }
}
