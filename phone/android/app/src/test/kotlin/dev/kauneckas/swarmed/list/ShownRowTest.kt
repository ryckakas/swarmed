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
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.everyStanding
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Sight
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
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
                up to "Shown",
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
        val app = compose.app
        val running = Running(app.hosts, app.pairer, app.pages, app.list)
        compose.draw {
            ListScreens(running, now, network, PageBehind(Sight(saysWhy = true), stands))
        }
        val before = compose.places()
        assertEquals(where, 1, before.map { it.second }.distinct().size)
        val said = mutableSetOf(shown())

        fun assertAsBefore() {
            compose.waitForIdle()
            said += shown()
            assertEquals("$where: ${shown()}", before, compose.places())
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
        assertTrue(
            "the words did change: $said",
            said.size > misfits.size + PageStands.Not.entries.size,
        )
    }
}
