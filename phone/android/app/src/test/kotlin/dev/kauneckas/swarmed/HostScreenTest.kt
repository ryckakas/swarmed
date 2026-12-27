package dev.kauneckas.swarmed

import androidx.compose.ui.geometry.Offset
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
        assertSays(Standing.Stopped, "Not connected", "The app itself ended")
        assertSays(Broke("link.rs"), "Something in the app broke", "at link.rs.")
        assertSays(over(ReachFailed.TryAgain), "The host cannot be reached", NEW)
        val gone = over(ReachFailed.NotReached(Unreached.Silent))
        assertSays(gone, "The host cannot be reached", NEW)
    }

    @Test
    fun `a revoked phone says so, deletes nothing and offers to pair again`() {
        show()
        val not = over(ReachFailed.NotPaired)
        assertSays(not, "This phone is not paired any more", "Nothing was deleted")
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
        val all = listOf(up(Way.Relay), reaching(Unreached.Phone), over(ReachFailed.NotPaired))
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
        assertEquals(listOf("try the key again"), compose.app.hosts.log)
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

    /** Of the heading, the only button and the version. */
    private fun places(): List<Offset> {
        val rest = listOf(compose.onNode(isHeading()), compose.onNodeWithText("Rust 1.2.3"))
        return (rest + compose.buttons()).map { it.fetchSemanticsNode().positionInRoot }
    }

    private fun up(way: Way) = Standing.Up(Welcome("0.4.40", null), way)

    private fun reaching(how: Unreached) = Standing.Reaching(ReachFailed.NotReached(how))

    private fun over(why: ReachFailed) = Standing.Over(why)

    private fun tooOld(side: Side) = ReachFailed.VersionsDoNotFit(side, "0.9.1")

    private companion object {
        const val NEW = "Pair again with a new code"
    }
}
