package dev.kauneckas.swarmed.list

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.PageBehind
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostSaid
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.everyFit
import dev.kauneckas.swarmed.hosts.everyStanding
import dev.kauneckas.swarmed.hosts.speaks
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Sight
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** The row of the host that is shown, which says why that is not connected. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class ShownRowTest : ShowsHosts() {
    private val link = MutableStateFlow<Standing?>(null)

    private fun shown() = compose.rows().last().second

    @Test
    fun `it says the cause, as the host's own screen has it, and nothing is read out by itself`() {
        hosts.knows(mac)
        val up = on(studio).link.value
        compose.runOnUiThread { hosts.shows(Shown.OnHost(studio, link)) }
        opensList()
        val fails = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
        val causes =
            listOf(
                null to "Shown. Connecting to the host",
                up to SHOWN,
                fails to "Shown. The host does not answer",
                Standing.Reaching(null) to "Shown. Connecting to the host",
            )
        for ((now, says) in causes) {
            link.value = now
            compose.waitForIdle()
            assertEquals(listOf("Paired", says), compose.rows().map { it.second })
            compose.onNodeWithText(says, useUnmergedTree = true).assertIsDisplayed()
        }
        link.value = up
        compose.app.network.value = Network.None
        compose.waitForIdle()
        assertEquals("Shown. This phone is offline", shown())
        val aloud = SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)
        compose.onNode(aloud, useUnmergedTree = true).assertDoesNotExist()
    }

    @Test
    fun `it says so if the host's key cannot be read`() {
        hosts.knows(mac)
        hosts.knows(studio)
        hosts.shown.value = Shown.KeyUnreadable(studio)
        compose.waitForIdle()
        compose.press("Your hosts")
        assertEquals("Shown. This phone cannot read its key for this host", shown())
        compose.back()
        compose.assertOn("Studio")
    }

    @Test
    fun `a host that has revoked the phone is the one that is shown still`() {
        hosts.knows(mac)
        val revoked = host("Studio", 7, HostColour.Blue, Stands.NotPaired)
        link.value = Standing.Over(ReachFailed.NotPaired)
        hosts.shown.value = Shown.OnHost(revoked, link)
        hosts.knows(revoked)
        opensList()
        assertEquals("Shown. This phone is not paired any more", shown())
        compose.press("Pair again")
        compose.assertOn("Pair with a host")
    }

    /** The words there are for each mark, of the host that is shown and of another one. */
    private val marks =
        mapOf(
            Fit.Fits to ("Shown. Swarmed 0.4.41" to "Paired. Swarmed 0.4.41 when last reached"),
            Broke("fits.rs:1") to
                ("Shown. Swarmed 0.4.41" to "Paired. Swarmed 0.4.41 when last reached"),
            Fit.Behind(Side.App) to
                ("Shown. Works now. Update this app in time" to "Paired. Update this app in time"),
            Fit.Behind(Side.Host) to
                (
                    "Shown. Works now. Update Swarmed there in time" to
                        "Paired. Was due for an update when last reached"
                ),
            Fit.Apart(Side.App) to ("Shown. Update this app" to "Paired. Update this app"),
            Fit.Apart(Side.Host) to
                (
                    "Shown. Update Swarmed on the host" to
                        "Paired. Was too old when last reached"
                ),
        )

    private fun Fit.says(version: String = "0.4.41") = HostSaid(version, speaks())

    /** Of a host that has a page, which the app gets by then. */
    private fun up(said: HostSaid): Standing {
        val page = (on(studio).link.value as Standing.Up).welcome.ui
        return Standing.Up(Welcome(said.version, said.speaks, page), Way.Relay)
    }

    @Test
    fun `with nothing amiss a row says which of the two has to be updated, or else the version`() {
        hosts.knows(mac)
        hosts.shows(Shown.OnHost(studio, link))
        opensList()
        assertEquals(everyFit.toSet(), marks.keys)
        for ((fit, says) in marks) {
            link.value = up(fit.says())
            hosts.knows(mac.copy(said = fit.says(), reached = 1))
            compose.waitForIdle()
            val (shown, other) = says
            assertEquals(listOf(other, shown), compose.rows().map { it.second })
            compose.onNodeWithText(shown, useUnmergedTree = true).assertIsDisplayed()
            compose.onNodeWithText(other, useUnmergedTree = true).assertIsDisplayed()
        }
        val aloud = SemanticsMatcher.keyIsDefined(SemanticsProperties.LiveRegion)
        compose.onNode(aloud, useUnmergedTree = true).assertDoesNotExist()
    }

    @Test
    fun `it says nothing of a host that never said anything, nor what is no version`() {
        hosts.knows(mac)
        hosts.shows(Shown.OnHost(studio, link))
        opensList()
        for (version in listOf("", "get.example", "0.4", "newest 0.4.41", "100.99.999")) {
            link.value = up(Fit.Fits.says(version))
            hosts.knows(mac.copy(said = Fit.Fits.says(version), reached = 1))
            compose.waitForIdle()
            assertEquals(listOf("Paired", "Shown"), compose.rows().map { it.second })
        }
        link.value = up(Fit.Fits.says("0.4.41 from get.example"))
        compose.waitForIdle()
        assertEquals(SHOWN, shown())
    }

    @Test
    fun `what is the matter with the link comes before all that was heard over it`() {
        val behind = studio.copy(said = Fit.Behind(Side.App).says(), reached = 1)
        hosts.shows(Shown.OnHost(behind, link))
        opensList()
        assertEquals("Shown. Connecting to the host", shown())
        link.value = up(Fit.Behind(Side.App).says())
        compose.waitForIdle()
        link.value = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
        compose.waitForIdle()
        assertEquals("Shown. The host does not answer", shown())
        link.value = Standing.Over(ReachFailed.VersionsDoNotFit(Side.App, "9.0.0", listOf(9u)))
        compose.waitForIdle()
        assertEquals("Shown. Update this app", shown())
        // What it says now counts, and not what is kept of the time before.
        link.value = up(Fit.Fits.says("0.4.42"))
        compose.waitForIdle()
        assertEquals("Shown. Swarmed 0.4.42", shown())
    }

    /** Any of the others may be shown while the list is open, and has to have the room by then. */
    @Test
    fun `every row is as high, whatever the cause, on any phone and with any text`() {
        // At 390 and 410 dp another cause is the longest than at the others, with large text.
        val upright = listOf(320, 390, 410).map { "w${it}dp-h${it * 2}dp-port" }
        for (size in upright + "w568dp-h320dp-land") {
            for (scale in listOf(1f, 1.3f, 1.8f, 2f)) {
                RuntimeEnvironment.setQualifiers("+$size")
                RuntimeEnvironment.setFontScale(scale)
                compose.activityRule.scenario.recreate()
                assertStays("$size, $scale")
            }
        }
    }

    private fun assertStays(where: String) {
        var now by mutableStateOf<Shown>(Shown.KeyUnreadable(studio))
        var network by mutableStateOf<Network>(Network.There(1))
        var stands by mutableStateOf<PageStands?>(null)
        hosts.all.value = listOf(mac, studio)
        hosts.gone.value = listOf(RemovedHost(attic.id, "Attic", HostColour.Green, isAsked = false))
        var newer by mutableStateOf(emptyList<String>())
        val app = compose.app
        val running = Running(app.hosts, app.pairer, app.pages, app.list, app.lock)
        compose.draw {
            val page = PageBehind(Sight(saysWhy = true), stands, studio.id, newer)
            ListScreens(running, now, network, page)
        }
        val before = compose.places()
        assertEquals(where, 1, before.map { it.second }.distinct().size)
        val said = mutableSetOf(shown())

        fun assertAsBefore() {
            compose.waitForIdle()
            said += shown()
            assertEquals("$where: ${compose.rows()}", before, compose.places())
        }
        for (standing in everyStanding + null) {
            now = Shown.OnHost(studio, MutableStateFlow(standing))
            assertAsBefore()
        }
        network = Network.There(1, wantsSignIn = true)
        now = Shown.OnHost(studio, MutableStateFlow(Standing.Reaching(null)))
        assertAsBefore()
        network = Network.None
        assertAsBefore()
        network = Network.There(1)
        now = on(studio)
        val misfits = listOf(Misfit.None, Misfit.Unreadable, Misfit.Old(99), Misfit.Lacks(999))
        for (each in misfits.map(PageStands::Unfit) + PageStands.Not.entries + PageStands.Comes) {
            stands = each
            assertAsBefore()
        }
        stands = null
        for (version in listOf("0.4.41", "99.99.999", "99999.99999.99999")) {
            for (fit in everyFit) {
                now = Shown.OnHost(studio, MutableStateFlow(up(fit.says(version))))
                hosts.all.value = listOf(mac.copy(said = fit.says(version), reached = 1), studio)
                newer = listOf("Photos in a message").takeIf { newer.isEmpty() }.orEmpty()
                assertAsBefore()
            }
        }
        assertTrue(
            "the words did change: $said",
            said.size > misfits.size + PageStands.Not.entries.size,
        )
    }
}
