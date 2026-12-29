package dev.kauneckas.swarmed.list

import android.os.Looper
import android.view.ViewGroup
import androidx.compose.ui.platform.ViewRootForTest
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.core.view.descendants
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.pressSpoken
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.text
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The list of hosts: how each stands, and from one of them to another. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class HostListScreenTest : ShowsHosts() {
    private val list get() = compose.app.list
    private val revoked = host("Attic", 9, HostColour.Green, Stands.NotPaired)

    @Test
    fun `each host has a row in the order of the names, which says how it stands`() {
        bothAreThere()
        knows(revoked)
        opensList()
        assertEquals(
            listOf(
                "Attic, Green" to "Not paired any more",
                "Mac, Blue" to "Shown",
                "Studio, Blue" to "Paired",
            ),
            rows(),
        )
        shows(studio)
        assertEquals(listOf("Not paired any more", "Paired", "Shown"), rows().map { it.second })
    }

    @Test
    fun `it is read out from the top to the bottom, and each button says which host it is for`() {
        bothAreThere()
        knows(revoked)
        opensList()
        val spoken =
            listOf(
                "More about Attic, Green",
                "Pair again",
                "Mac, Blue",
                "More about Mac, Blue",
                "Studio, Blue",
                "More about Studio, Blue",
                "Pair with another host",
            )
        assertEquals(spoken, compose.buttons().map { it.text() })
        assertEquals("show this host", row("Studio, Blue").label())
    }

    @Test
    fun `with one host alone it has that one, and leads to a pairing and back`() {
        shows(studio)
        draws(studio, "#ffffff")
        opensList()
        assertEquals(listOf("Studio, Blue" to "Shown"), rows())
        compose.press("Pair with another host")
        compose.assertOn("Pair with a host")
        compose.back()
        compose.assertOn("Your hosts")
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
    }

    /** With the largest text on a small phone too, where the longer words have two lines. */
    @Test
    @Config(qualifiers = "w320dp-h568dp-port")
    fun `the shown host says whether it is connected, and nothing moves as that changes`() {
        for (scale in listOf(1f, 2f)) {
            RuntimeEnvironment.setFontScale(scale)
            compose.activityRule.scenario.recreate()
            val link = MutableStateFlow<Standing?>(null)
            hosts.knows(mac)
            hosts.shows(Shown.OnHost(studio, link))
            opensList()
            val before = places()
            val up = on(studio).link.value
            val fails = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
            for ((now, says) in listOf(null to NO_LINK, up to "Shown", fails to NO_LINK)) {
                link.value = now
                compose.waitForIdle()
                assertEquals(says, rows().last().second)
                assertEquals("$scale, $says", before, places())
            }
            link.value = up
            compose.app.network.value = Network.None
            compose.waitForIdle()
            assertEquals("no network", NO_LINK, rows().last().second)
            compose.app.network.value = Network.There(1)
        }
    }

    @Test
    fun `a host whose key cannot be read says so where it is shown`() {
        knows(mac)
        knows(studio)
        hosts.shown.value = Shown.KeyUnreadable(studio)
        compose.waitForIdle()
        compose.press("Your hosts")
        assertEquals(listOf("Paired", "Its key cannot be read"), rows().map { it.second })
        compose.back()
        compose.assertOn("Studio")
    }

    @Test
    fun `a press on another host has its row say that it opens, and nothing moves`() {
        bothAreThere()
        opensList()
        val before = places()
        hosts.letGo = CompletableDeferred()
        compose.pressSpoken("Studio, Blue")
        assertEquals(listOf("Shown", "Opening"), rows().map { it.second })
        val turns = hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate)
        compose.onNode(turns).assertIsDisplayed()
        assertEquals(before, places())
        compose.pressSpoken("Mac, Blue")
        compose.pressSpoken("Studio, Blue")
        assertEquals("one at a time", listOf("show"), hosts.log)
        compose.assertOn("Your hosts")

        // The old link is let go of only after this, and nobody waits for that.
        shows(studio)
        compose.onNode(isHeading()).assertDoesNotExist()
        assertEquals(Place.Seen, page(studio).place)
        hosts.letGo.complete(Unit)
        opensList()
        compose.onNode(turns).assertDoesNotExist()
        assertEquals(listOf("Paired", "Shown"), rows().map { it.second })
    }

    @Test
    fun `there and back, frame by frame, the user sees nothing but the list and then the page`() {
        bothAreThere()
        hosts.showing = { id -> hosts.shows(on(listOf(studio, mac).first { it.id == id })) }
        for ((chosen, spoken) in listOf(studio to "Studio, Blue", mac to "Mac, Blue")) {
            opensList()
            compose.mainClock.autoAdvance = false
            row(spoken).performClick()
            val seen =
                List(FRAMES) {
                    compose.mainClock.advanceTimeByFrame()
                    compose.waitForIdle()
                    whatIsSeen()
                }
            compose.mainClock.autoAdvance = true
            assertEquals(listOf("Your hosts", chosen.name), seen.distinct())
        }
    }

    /** The page may hear that the list closes a moment after that, with a frame between the two. */
    @Test
    fun `whenever a frame is drawn as a host opens, it has the list still or the page`() {
        bothAreThere()
        hosts.showing = { hosts.shows(on(studio)) }
        opensList()
        compose.mainClock.autoAdvance = false
        val looper = shadowOf(Looper.getMainLooper())
        // Before, since asking the rule for the activity has everything done that waits.
        val list = compose.app.list
        val window = compose.activity.window.decorView as ViewGroup
        list.choose(studio.id)
        val seen = mutableListOf(window.headingsDrawn())
        while (!looper.isIdle && seen.size < FRAMES) {
            looper.runOneTask()
            seen += window.headingsDrawn()
        }
        assertEquals(listOf(listOf("Your hosts"), emptyList()), seen.distinct())
    }

    @Test
    fun `a press on the host that is shown only closes the list`() {
        bothAreThere()
        opensList()
        compose.pressSpoken("Mac, Blue")
        compose.onNode(isHeading()).assertDoesNotExist()
        assertEquals(Place.Seen, page(mac).place)
        assertEquals(emptyList<String>(), hosts.log)
    }

    @Test
    fun `a host that says no as it is chosen leaves the user in the list, which says so`() {
        bothAreThere()
        opensList()
        hosts.showing = { hosts.knows(host("Studio", 7, stands = Stands.NotPaired)) }
        compose.pressSpoken("Studio, Blue")
        compose.assertOn("Your hosts")
        assertEquals(listOf("Shown", "Not paired any more"), rows().map { it.second })
        hosts.showing = {}
        compose.pressSpoken("Mac, Blue")
        assertEquals("the next press does what it says", Place.Seen, page(mac).place)
    }

    @Test
    fun `a host that is not paired any more leads to a pairing alone, and to its own screen`() {
        bothAreThere()
        knows(revoked)
        opensList()
        row("Attic, Green").assertHasNoClickAction()
        compose.press("Pair again")
        compose.assertOn("Pair with a host")
        compose.back()
        compose.assertOn("Your hosts")
        compose.pressSpoken("More about Attic, Green")
        compose.assertOn("Attic")
        assertEquals(emptyList<String>(), hosts.log)
    }

    /** There is no page then, and so nothing above one that would lead to the others. */
    @Test
    fun `from the screen of a host that has revoked the phone the user gets to another one`() {
        shows(mac)
        draws(mac, "#ffffff")
        hosts.shows(Shown.OnHost(revoked, MutableStateFlow(Standing.Over(ReachFailed.NotPaired))))
        compose.waitForIdle()
        compose.assertOn("Attic")
        hosts.showing = { hosts.shows(on(mac)) }
        compose.press("Your hosts")
        compose.pressSpoken("Mac, Blue")
        assertEquals(Place.Seen, page(mac).place)
    }

    @Test
    fun `twelve hosts, one without a name and some with long ones, can all be reached`() {
        val names =
            List(9) { "Host ${it + 1}" } + listOf("", LONG, "\u05de\u05d7\u05e9\u05d1 7!")
        val all = names.mapIndexed { index, name -> host(name, (index + 20).toByte()) }
        for ((size, scale) in listOf("w411dp-h891dp" to 1f, "w320dp-h496dp" to 2f)) {
            RuntimeEnvironment.setQualifiers("+$size")
            RuntimeEnvironment.setFontScale(scale)
            compose.activityRule.scenario.recreate()
            all.forEach(hosts::knows)
            shows(all.first())
            opensList()
            assertEquals(12, rows().size)
            for (host in all) {
                val called = "${host.name.ifEmpty { "A host without a name" }}, Blue"
                val spoken = rows().map { it.first }.single { called in it.withoutSigns() }
                row(spoken).performScrollTo().assertIsDisplayed()
                val more = compose.onNodeWithContentDescription("More about $spoken")
                more.assertIsDisplayed()
            }
            compose.onNodeWithText("Pair with another host").assertIsDisplayed()
            compose.back()
        }
    }

    @Test
    fun `turning the phone changes nothing while a host opens`() {
        bothAreThere()
        opensList()
        hosts.letGo = CompletableDeferred()
        compose.pressSpoken("Studio, Blue")
        compose.activityRule.scenario.recreate()
        compose.assertOn("Your hosts")
        assertEquals(listOf("Shown", "Opening"), rows().map { it.second })
        shows(studio)
        assertFalse(list.isOpen())
    }

    private fun HostList.isOpen(): Boolean {
        val isOpen = compose.app.pages.ownScreen.isOpen.value
        assertTrue("it is where the user begins", isOpen || one.value == null)
        return isOpen
    }

    private fun bothAreThere() {
        shows(studio)
        draws(studio, "#201828")
        shows(mac)
        draws(mac, "#ffffff")
    }

    private fun knows(host: KnownHost) {
        hosts.knows(host)
        compose.waitForIdle()
    }

    private fun row(spoken: String) = compose.onNodeWithContentDescription(spoken)

    private val aRow = SemanticsMatcher.keyIsDefined(SemanticsProperties.StateDescription)

    /** What is read out of each row, from the top to the bottom. */
    private fun rows(): List<Pair<String, String>> =
        compose
            .onAllNodes(aRow)
            .fetchSemanticsNodes()
            .sortedBy { it.positionInRoot.y }
            .map {
                val name = it.config[SemanticsProperties.ContentDescription].single()
                name to it.config[SemanticsProperties.StateDescription]
            }

    /** Where each row begins and ends. */
    private fun places(): List<Pair<Float, Int>> =
        compose
            .onAllNodes(aRow)
            .fetchSemanticsNodes()
            .map { it.positionInRoot.y to it.size.height }
            .sortedBy { it.first }

    private fun SemanticsNodeInteraction.label(): String? =
        fetchSemanticsNode().config[SemanticsActions.OnClick].label

    /** What the next frame has, without waiting for anything else, as the rule of the test would. */
    private fun ViewGroup.headingsDrawn(): List<String> {
        compose.mainClock.advanceTimeByFrame()
        val root = descendants.filterIsInstance<ViewRootForTest>().single().semanticsOwner
        return root
            .getAllSemanticsNodes(mergingEnabled = true)
            .filter { SemanticsProperties.Heading in it.config }
            .map { it.config[SemanticsProperties.Text].joinToString { text -> text.text } }
    }

    /** The heading of the app's own screen, or the host whose page is before the user. */
    private fun whatIsSeen(): String {
        val headings = compose.onAllNodes(isHeading()).fetchSemanticsNodes()
        val page = listOf(studio, mac).filter { page(it).place == Place.Seen }.map { it.name }
        val own =
            headings.map {
                it.config
                    .getOrNull(SemanticsProperties.Text)
                    .orEmpty()
                    .joinToString { text -> text.text }
            }
        return (own + page).joinToString(" and ")
    }

    /** Without what the app puts around a name that is written the other way round. */
    private fun String.withoutSigns() =
        filterNot {
            Character.getType(it) ==
                Character.FORMAT.toInt()
        }

    private companion object {
        const val NO_LINK = "Shown, not connected"
        const val FRAMES = 20
        const val LONG = "A name that goes on for as long as any name of a host may be"
    }
}
