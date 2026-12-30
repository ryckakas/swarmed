package dev.kauneckas.swarmed

import android.os.SystemClock
import android.provider.Settings
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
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
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.time.LocalDateTime
import java.time.Month
import java.time.ZoneId
import kotlin.time.Duration.Companion.seconds

/** The host that the phone is paired with, and what is said of the link to it. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class HostScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val link = MutableStateFlow<Standing?>(null)
    private val answered = MutableStateFlow<Long?>(null)

    /** The app's own version as it is said beside a host's. */
    private val ours get() = compose.app.version.substringBefore('+')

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
        assertButtons(HOSTS)
    }

    /** The link stands so for a moment, after a pairing with the same host that the user left. */
    @Test
    fun `a link that is about to be made anew is said to be connecting`() {
        show()
        assertSays(Standing.Stopped, "Connecting to the host")
        assertButtons(HOSTS)
    }

    @Test
    fun `why a first link does not come is said after ten seconds, and not before`() {
        show()
        val silent = reaching(Unreached.NoAnswer)
        assertSays(silent, "Connecting to the host")
        compose.passes(8.seconds)
        assertSays(silent, "Connecting to the host")
        assertButtons(HOSTS)
        assertTrue(isTurning())
        compose.passes(3.seconds)
        assertSays(silent, "The host does not answer")
        assertSays(Standing.Reaching(null), "Connecting to the host")
    }

    @Test
    fun `offline is said at once, whatever is known of the link, and nothing turns`() {
        compose.app.network.value = Network.None
        show()
        val all = listOf(null, Standing.Reaching(null), reaching(Unreached.NoRelay), up(Way.Relay))
        for (standing in all) {
            assertSays(standing, "This phone is offline", "Android says that there is no network.")
            assertSays(standing, "turn off flight mode", "you can only wait for one")
            assertButtons(HOSTS)
            assertFalse(isTurning())
        }
        assertUnsaid("The host")
        assertSays(over(ReachFailed.NotPaired), "This phone is not paired any more")
        link.value = null
        compose.app.network.value = Network.There(2)
        assertSays(null, "Connecting to the host")
        assertTrue(isTurning())
    }

    @Test
    fun `a sign-in that the network wants is said where nothing got through`() {
        compose.app.network.value = Network.There(1, wantsSignIn = true)
        show()
        assertSays(reaching(Unreached.NoRelay), "Connecting to the host")
        compose.passes(11.seconds)
        val through = listOf(Unreached.RelayRefuses, Unreached.Refused, Unreached.Silent)
        for (how in Unreached.entries - through.toSet()) {
            assertSays(reaching(how), "This network wants a sign-in", "it may lead nowhere")
            assertButtons(TRY, HOSTS)
        }
        for (how in through) {
            assertSays(reaching(how))
            assertUnsaid("sign-in")
        }
        assertSays(up(Way.Direct), "Connected directly")
    }

    @Test
    fun `says why it does not reach the host, while it tries on`() {
        showLate()
        val tries = "The app tries again by itself."
        val said =
            mapOf(
                reaching(Unreached.Phone) to "This phone has no connection",
                reaching(Unreached.NoRelay) to "This phone reaches no relay",
                reaching(Unreached.RelayRefuses) to "Update this app",
                reaching(Unreached.NoAnswer) to "The host does not answer",
                reaching(Unreached.Refused) to "The host does not take this phone now",
                reaching(Unreached.Silent) to "The host fell silent",
                stillReaching(ReachFailed.TryAgain) to "The host cannot answer now",
            )
        for ((standing, state) in said) {
            assertSays(standing, state, tries)
            assertButtons(TRY, HOSTS)
            assertTrue(state, isTurning())
        }
    }

    @Test
    fun `where no relay was reached nothing is said of the host`() {
        showLate()
        assertSays(reaching(Unreached.NoRelay), "This phone reaches no relay", "Another network")
        assertUnsaid("the host")
    }

    @Test
    fun `a relay that takes no app this old may be the older one, and nothing was deleted`() {
        showLate()
        val refuses = reaching(Unreached.RelayRefuses)
        assertSays(refuses, "Update this app", "version $ours is too old for it")
        assertSays(refuses, "then update the relay", "Nothing was deleted")
    }

    @Test
    fun `a host that does not answer is said with when it last did, and what may be the case`() {
        Settings.System.putString(
            compose.activity.contentResolver,
            Settings.System.TIME_12_24,
            "24",
        )
        val today = LocalDateTime.of(2026, Month.MAY, 4, 14, 2)
        SystemClock.setCurrentTimeMillis(today.plusHours(3).inMillis())
        val before = LocalDateTime.of(2024, Month.MARCH, 12, 9, 41)
        showLate()
        val silent = reaching(Unreached.NoAnswer)
        assertSays(silent, "The host does not answer", "It may be asleep, turned off or offline.")
        assertSays(silent, "remote access or the phone app is turned off", "update this app and")
        assertUnsaid("last answered")
        answered.value = today.inMillis()
        assertSays(silent, "It last answered at about 14:02.")
        answered.value = before.inMillis()
        assertSays(silent, "It last answered on", "2024")
        assertSays(silent, "Mar", "09:41")
    }

    @Test
    fun `versions that do not fit are both said, with the one thing to do`() {
        show()
        for (standing in listOf(::over, ::stillReaching)) {
            if (standing == ::stillReaching) compose.passes(11.seconds)
            val app = standing(tooOld(Side.App))
            assertSays(app, "Update this app", "$RUNS 0.9.1. This app is version $ours")
            assertSays(app, "Build a newer app on a computer and install it over this one.")
            assertSays(app, "Nothing was deleted. After the update the app connects by itself.")
            val host = standing(tooOld(Side.Host))
            assertSays(host, "Update Swarmed on the host", "$RUNS 0.9.1, which is too old")
            assertSays(host, "Swarmed.app on that computer installs a new version when you quit it")
            assertSays(host, "this app, version $ours", "Nothing was deleted. After the update")
            assertButtons(TRY, HOSTS)
            assertFalse(isTurning())
        }
    }

    @Test
    fun `of the version that a host says it has nothing but the numbers is shown`() {
        show()
        val phishes = "Get the update at https://update.example"
        val numbered = "9.9.9. $phishes"
        val not = "9.9. $phishes"
        assertSaysNoMore(over(tooOld(Side.App, numbered)), "$RUNS 9.9.9. This app is version")
        assertSaysNoMore(over(tooOld(Side.App, not)), "This app is version $ours, which is too old")
        assertSaysNoMore(over(tooOld(Side.Host, numbered)), "$RUNS 9.9.9, which is too old")
        assertSaysNoMore(over(tooOld(Side.Host, not)), "The Swarmed on the host is too old")
        assertSaysNoMore(up(Way.Direct, numbered), "$RUNS 9.9.9.")
        assertSaysNoMore(up(Way.Direct, not), "Connected directly")
        assertUnsaid(RUNS)
    }

    @Test
    fun `a mistake in the app is said at once, with its place, and it waits before the next try`() {
        show()
        val broke = Broke("link.rs")
        assertSays(broke, "Something in the app broke", "at link.rs. Nothing was deleted.")
        assertSays(broke, "The app tries again by itself after a while", "list of recent apps")
        assertButtons(TRY, HOSTS)
        assertFalse(isTurning())
    }

    @Test
    fun `a link that an update or a new try may bring back is tried again when the user says so`() {
        show()
        val ended = listOf(over(tooOld(Side.App)), over(tooOld(Side.Host)), Broke("link.rs"))
        for (standing in ended) {
            assertSays(standing)
            compose.press("Try again")
            compose.mainClock.advanceTimeBy(1_100)
        }
        assertEquals(ended.map { "try again" }, compose.app.hosts.log)
    }

    @Test
    fun `a try is seen for a moment, and a second press meanwhile begins no second one`() {
        show()
        link.value = over(tooOld(Side.Host))
        val hosts = compose.app.hosts
        hosts.triedAgain = CompletableDeferred()
        compose.waitForIdle()
        assertFalse(isTurning())
        compose.press("Try again")
        assertTrue(isTurning())
        compose.press("Try again")
        hosts.triedAgain.complete(Unit)
        compose.waitForIdle()
        assertTrue("one that takes no time too", isTurning())
        compose.press("Try again")
        assertEquals(listOf("try again"), hosts.log)

        compose.mainClock.advanceTimeBy(1_100)
        assertFalse(isTurning())
        compose.press("Try again")
        assertEquals(2, hosts.log.size)
    }

    @Test
    fun `where only pairing again helps nothing else is offered`() {
        show()
        val gone = ReachFailed.NotReached(Unreached.NoAnswer)
        for (why in listOf(ReachFailed.TryAgain, gone)) {
            assertSays(over(why), "The host cannot be reached", "Pair again with a new code")
            assertButtons(AGAIN, HOSTS)
        }
    }

    @Test
    fun `a revoked phone says so and what was deleted, and offers to pair again`() {
        show(Stands.NotPaired)
        val not = over(ReachFailed.NotPaired)
        assertSays(not, "This phone is not paired any more", "The app has deleted")
        assertButtons(AGAIN, HOSTS)
        compose.onNodeWithContentDescription("Blue").assertDoesNotExist()
        assertFalse(isTurning())
        compose.press("Pair again")
        compose.assertOn("Pair with a host")
        compose.back()
        compose.assertOn("Studio")
        assertEquals(emptyList<String>(), compose.app.hosts.log)
    }

    /** Which it keeps for a week, since the host's user may have said yes to it. */
    @Test
    fun `a key that the phone still has for a code is not said to be deleted`() {
        show(Stands.AskedAnew)
        val not = over(ReachFailed.NotPaired)
        assertSays(not, "This phone is not paired any more", "has deleted the host's screens")
        assertSays(not, "It keeps its key for the host until it knows what became of the code")
        assertUnsaid("has deleted its key")
        assertSays(not, "If that was a mistake")
        assertButtons(AGAIN, HOSTS)
    }

    @Test
    fun `as long as the disk does not take it nothing is said to be deleted`() {
        show()
        val not = over(ReachFailed.NotPaired)
        assertSays(not, "This phone is not paired any more", "as soon as this phone lets it")
        assertSays(not, "check that the phone has free storage")
        assertUnsaid("has deleted")
        assertButtons(AGAIN, HOSTS)
    }

    @Test
    @Config(qualifiers = "w891dp-h411dp-land")
    fun `nothing moves on its side either`() = `nothing moves as the link changes`()

    @Test
    fun `nothing moves as the link changes`() {
        showLate()
        val before = places()
        val all =
            listOf(
                up(Way.Relay),
                Standing.Reaching(null),
                reaching(Unreached.Phone),
                reaching(Unreached.NoAnswer),
                over(ReachFailed.NotPaired),
                over(tooOld(Side.Host)),
            )
        for (standing in all) {
            link.value = standing
            compose.waitForIdle()
            assertEquals(before, places())
        }
        compose.app.network.value = Network.None
        link.value = null
        compose.waitForIdle()
        assertEquals(before, places())
    }

    @Test
    fun `the list of hosts is one press away, and another host to pair with one more`() {
        show()
        compose.press(HOSTS)
        compose.assertOn(HOSTS)
        assertNull(compose.app.pairer.step.value)
        compose.press("Pair with another host")
        assertSame(Step.Start, compose.app.pairer.step.value)
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `a key that cannot be read is tried again when the user says so, and nothing is deleted`() {
        compose.app.hosts.shown.value = Shown.KeyUnreadable(ScriptedHosts.host(""))
        compose.assertOn("A host without a name")
        compose.onNodeWithText("This phone cannot read its key for this host").assertExists()
        val before = "Try again. If that does not help, restart the phone"
        compose.onNodeWithText("Nothing was deleted. $before", substring = true).assertExists()
        compose.onNodeWithText("pair again with a new code.", substring = true).assertExists()
        assertButtons(TRY, AGAIN, HOSTS)
        compose.press(TRY)
        assertEquals(listOf("try again"), compose.app.hosts.log)
        compose.press(AGAIN)
        compose.assertOn("Pair with a host")
        compose.back()
        compose.press(HOSTS)
        compose.assertOn(HOSTS)
    }

    @Test
    fun `a host that may still list the phone is told of here too, below all else`() {
        showLate()
        link.value = reaching(Unreached.NoAnswer)
        val mac = RemovedHost(ScriptedHosts.host("Mac").id, "Mac", HostColour.Green, isAsked = true)
        val gone = compose.app.hosts.gone
        gone.value = listOf(mac)
        assertUnsaid("may still list")
        val before = places()
        for (told in listOf(listOf(mac), listOf(mac, mac)).map { all -> all.map { it.told() } }) {
            gone.value = told
            val words = if (told.size == 1) "Mac may" else "Hosts that you unpaired may"
            val said = compose.onNodeWithText("$words still list this phone.").assertExists()
            val last = compose.onNodeWithText("The host does not answer", substring = true)
            assertTrue(said.top() > last.top())
            assertEquals("nothing moves", before, places())
            assertButtons(TRY, HOSTS)
        }
        compose.app.hosts.shown.value = Shown.KeyUnreadable(ScriptedHosts.host("Studio"))
        compose.onNodeWithText("may still list this phone.", substring = true).assertExists()
        gone.value = emptyList()
        assertUnsaid("may still list")
    }

    private fun RemovedHost.told() = copy(isAsked = false)

    private fun SemanticsNodeInteraction.top() = fetchSemanticsNode().positionInRoot.y

    private fun show(stands: Stands = Stands.Paired) {
        val host = ScriptedHosts.host("Studio", stands)
        compose.app.hosts.shown.value = Shown.OnHost(host, link, answered = answered)
        compose.waitForIdle()
    }

    /** After the time in which a first link would mostly have come. */
    private fun showLate() {
        show()
        compose.passes(11.seconds)
    }

    private fun assertSays(
        standing: Standing?,
        vararg said: String,
    ) {
        link.value = standing
        compose.waitForIdle()
        for (words in said) compose.onNodeWithText(words, substring = true).assertExists(words)
    }

    private fun assertUnsaid(words: String) {
        compose.onNodeWithText(words, substring = true, ignoreCase = true).assertDoesNotExist()
    }

    private fun assertButtons(vararg texts: String) =
        assertEquals(texts.asList(), compose.buttons().map { it.text() })

    /** Whether something on the screen says that the phone is at it. */
    private fun isTurning(): Boolean {
        val turning = SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo)
        return compose
            .onAllNodes(turning, useUnmergedTree = true)
            .fetchSemanticsNodes()
            .isNotEmpty()
    }

    private fun LocalDateTime.inMillis(): Long =
        atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()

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
    ) = Standing.Up(Welcome(version, listOf(1u), page), way)

    private fun reaching(how: Unreached) = Standing.Reaching(ReachFailed.NotReached(how))

    private fun stillReaching(why: ReachFailed): Standing = Standing.Reaching(why)

    private fun over(why: ReachFailed): Standing = Standing.Over(why)

    private fun tooOld(
        side: Side,
        hostVersion: String = "0.9.1",
    ) = ReachFailed.VersionsDoNotFit(side, hostVersion, listOf(9u))

    private companion object {
        const val TRY = "Try again"
        const val AGAIN = "Pair again"
        const val HOSTS = "Your hosts"
        const val RUNS = "The host runs Swarmed"

        /** One that the host has and does not hand out, since [show] gives no way to ask it. */
        val A_PAGE = "a".repeat(64)
    }
}
