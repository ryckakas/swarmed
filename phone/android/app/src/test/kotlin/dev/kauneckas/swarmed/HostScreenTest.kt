package dev.kauneckas.swarmed

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The host that the phone is paired with, and what is said of the link to it. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class HostScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val link = MutableStateFlow<Standing?>(null)

    @Test
    fun `says which way it is connected, and with which version`() {
        show()
        compose.assertOn("Studio")
        compose.onNodeWithContentDescription("Blue").assertIsDisplayed()
        assertSays(null, "Connecting to the host")
        assertSays(up(Way.Direct), "Connected directly", "The host runs Swarmed 0.4.40.")
        assertSays(up(Way.Relay), "Connected through a relay", "The host runs Swarmed 0.4.40.")
    }

    @Test
    fun `with the link up its screens load, and it is said if it has none`() {
        show()
        assertSays(up(Way.Direct), "Connected directly", "The host's screens are loading.")
        val none = up(Way.Direct, page = null)
        assertSays(none, "Update Swarmed on the host", "has no screens for this app")
        assertEquals(listOf("Scan or paste a code"), compose.buttons().map { it.text() })
        assertSays(reaching(Unreached.Phone), "Connecting to the host", "has no connection")
    }

    /** The link stands so for a moment, after a pairing with the same host that the user left. */
    @Test
    fun `a link that is about to be made anew is said to be connecting`() {
        show()
        assertSays(Standing.Stopped, "Connecting to the host")
        assertEquals(listOf("Scan or paste a code"), compose.buttons().map { it.text() })
    }

    @Test
    fun `of the version that a host says it has nothing but the numbers is shown`() {
        show()
        val phishes = "Get the update at https://update.example"
        val numbered = "9.9.9. $phishes"
        val not = "9.9. $phishes"
        for (stands in listOf(::over, ::stillReaching)) {
            assertSaysNoMore(stands(tooOld(Side.App, numbered)), "$RUNS 9.9.9, and this app is")
            assertSaysNoMore(stands(tooOld(Side.App, not)), "This app is too old for the Swarmed")
            assertSaysNoMore(stands(tooOld(Side.Host, numbered)), "$RUNS 9.9.9, which is too old")
            assertSaysNoMore(stands(tooOld(Side.Host, not)), "The Swarmed on the host is too old")
        }
        assertSaysNoMore(up(Way.Direct, numbered), "$RUNS 9.9.9.")
        assertSaysNoMore(up(Way.Direct, not), "Connected directly")
        compose.onNodeWithText(RUNS, substring = true).assertDoesNotExist()
    }

    @Test
    fun `says why it does not reach the host, while it tries on`() {
        show()
        val connecting = "Connecting to the host"
        assertSays(reaching(Unreached.Phone), connecting, "This phone has no connection.")
        assertSays(
            reaching(Unreached.NoAnswer),
            connecting,
            "The host does not answer. Check first that this phone is online",
        )
        assertSays(reaching(Unreached.Refused), connecting, "does not take this phone now")
        assertSays(reaching(Unreached.Silent), connecting, "said nothing")
        assertSays(Standing.Reaching(ReachFailed.TryAgain), connecting, "cannot answer now")
        assertSays(Standing.Reaching(tooOld(Side.App)), connecting, "this app is too old")
        assertSays(Standing.Reaching(tooOld(Side.Host)), connecting, "too old for this app")
        assertSays(Standing.Reaching(ReachFailed.NotPaired), connecting, "The host says so")
    }

    @Test
    fun `says why it tries no more`() {
        show()
        assertSays(over(tooOld(Side.App)), "Update this app", "this app is too old for it")
        assertSays(over(tooOld(Side.Host)), "Update Swarmed on the host", "too old for this app")
        assertSays(Broke("link.rs"), "Something in the app broke", "at link.rs. Try again. If it")
        assertSays(Broke("link.rs"), "Something in the app broke", "in the list of recent apps")
        assertSays(over(ReachFailed.TryAgain), "The host cannot be reached", NEW)
        val gone = over(ReachFailed.NotReached(Unreached.Silent))
        assertSays(gone, "The host cannot be reached", NEW)
    }

    @Test
    fun `a link that an update or a new try may bring back is tried again when the user says so`() {
        show()
        val ended = listOf(over(tooOld(Side.App)), over(tooOld(Side.Host)), Broke("link.rs"))
        for (standing in ended) {
            link.value = standing
            compose.waitForIdle()
            val offered = compose.buttons().map { it.text() }
            assertEquals("$standing", listOf("Try again", "Scan or paste a code"), offered)
            compose.press("Try again")
        }
        assertEquals(ended.map { "try again" }, compose.app.hosts.log)
        compose.press("Scan or paste a code")
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `while it is tried again the ring turns, and a second press begins no second try`() {
        show()
        link.value = over(tooOld(Side.Host))
        val hosts = compose.app.hosts
        hosts.triedAgain = CompletableDeferred()
        val turning = SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo)
        compose.onNode(turning, useUnmergedTree = true).assertDoesNotExist()
        compose.press("Try again")
        compose.onNode(turning, useUnmergedTree = true).assertExists()
        compose.press("Try again")
        assertEquals(listOf("try again"), hosts.log)

        hosts.triedAgain.complete(Unit)
        compose.waitForIdle()
        compose.onNode(turning, useUnmergedTree = true).assertDoesNotExist()
        compose.press("Try again")
        assertEquals(2, hosts.log.size)
    }

    @Test
    fun `where only pairing again helps nothing else is offered`() {
        show()
        val gone = ReachFailed.NotReached(Unreached.NoAnswer)
        for (why in listOf(ReachFailed.NotPaired, ReachFailed.TryAgain, gone)) {
            link.value = over(why)
            compose.waitForIdle()
            assertEquals("$why", listOf("Pair again"), compose.buttons().map { it.text() })
        }
    }

    @Test
    fun `a revoked phone says so and what was deleted, and offers to pair again`() {
        show()
        val not = over(ReachFailed.NotPaired)
        assertSays(not, "This phone is not paired any more", "The app has deleted")
        assertEquals(listOf("Pair again"), compose.buttons().map { it.text() })
        compose.press("Pair again")
        compose.assertOn("Pair with a host")
        compose.back()
        compose.assertOn("Studio")
        assertEquals(emptyList<String>(), compose.app.hosts.log)
    }

    @Test
    fun `nothing moves as the link changes`() {
        show()
        val before = places()
        val all =
            listOf(
                up(Way.Relay),
                reaching(Unreached.Phone),
                over(ReachFailed.NotPaired),
                over(tooOld(Side.Host)),
            )
        for (standing in all) {
            link.value = standing
            compose.waitForIdle()
            assertEquals(before, places())
        }
    }

    @Test
    fun `another code can be scanned or pasted from here`() {
        show()
        compose.press("Scan or paste a code")
        assertSame(Step.Start, compose.app.pairer.step.value)
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `a key that cannot be read is tried again when the user says so, and nothing is deleted`() {
        compose.app.hosts.shown.value = Shown.KeyUnreadable(ScriptedHosts.host(""))
        compose.assertOn("A host without a name")
        compose.onNodeWithText("This phone cannot read its key for this host").assertExists()
        assertEquals(listOf("Try again", "Pair again"), compose.buttons().map { it.text() })
        compose.press("Try again")
        assertEquals(listOf("try again"), compose.app.hosts.log)
        compose.press("Pair again")
        compose.assertOn("Pair with a host")
    }

    private fun show() {
        compose.app.hosts.shown.value = Shown.OnHost(ScriptedHosts.host("Studio"), link)
        compose.waitForIdle()
    }

    private fun assertSays(
        standing: Standing?,
        state: String,
        more: String? = null,
    ) {
        link.value = standing
        compose.waitForIdle()
        compose.onNodeWithText(state, substring = true).assertIsDisplayed()
        more?.let { compose.onNodeWithText(it, substring = true).assertExists() }
    }

    private fun assertSaysNoMore(
        standing: Standing,
        said: String,
    ) {
        assertSays(standing, said)
        compose.onNodeWithText("example", substring = true).assertDoesNotExist()
    }

    /** Of the heading, the last button and the version. */
    private fun places(): List<Offset> {
        val rest = listOf(compose.onNode(isHeading()), compose.onNodeWithText("Rust 1.2.3"))
        return (rest + compose.buttons().last()).map { it.fetchSemanticsNode().positionInRoot }
    }

    private fun up(
        way: Way,
        version: String = "0.4.40",
        page: String? = A_PAGE,
    ) = Standing.Up(Welcome(version, page), way)

    private fun reaching(how: Unreached) = Standing.Reaching(ReachFailed.NotReached(how))

    private fun stillReaching(why: ReachFailed): Standing = Standing.Reaching(why)

    private fun over(why: ReachFailed): Standing = Standing.Over(why)

    private fun tooOld(
        side: Side,
        hostVersion: String = "0.9.1",
    ) = ReachFailed.VersionsDoNotFit(side, hostVersion)

    private companion object {
        const val NEW = "Pair again with a new code"
        const val RUNS = "The host runs Swarmed"

        /** One that the host has and does not hand out, since [show] gives no way to ask it. */
        val A_PAGE = "a".repeat(64)
    }
}
