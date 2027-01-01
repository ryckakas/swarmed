package dev.kauneckas.swarmed

import android.view.View
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.height
import androidx.compose.ui.unit.width
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.HostPage
import dev.kauneckas.swarmed.page.KeptDrafts
import dev.kauneckas.swarmed.page.PageFiles
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.page.ScriptedPage
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import dev.kauneckas.swarmed.page.sha256
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.File

/** What the app itself has above a host's page: whose it is, and lines that wait for an OK. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight-mdpi")
class AbovePageTest : ShowsHosts() {
    private val room get() =
        compose
            .onRoot()
            .getUnclippedBoundsInRoot()
            .height.value

    @Test
    fun `with one host there is nothing, and the page has all of the window`() {
        shows(studio)
        assertPageHasAll()
        draws(studio, "#201828")
        assertPageHasAll()
        strip("Studio, Blue").assertDoesNotExist()
        opensList()
        compose.back()
        assertPageHasAll()
    }

    @Test
    fun `with two it says whose page it is, in one height above each, and leads to the list`() {
        bothAreThere()
        for ((host, spoken) in listOf(mac to "Mac, Blue", studio to "Studio, Blue")) {
            shows(host)
            val strip = strip(spoken).assertHeightIsEqualTo(STRIP.dp).getUnclippedBoundsInRoot()
            assertEquals(DpOffset.Zero, DpOffset(strip.left, strip.top))
            assertEquals(compose.onRoot().getUnclippedBoundsInRoot().width, strip.width)
            assertEquals(STRIP, top(host))
            assertEquals(room - STRIP, height(host))
            compose.pressSpoken(spoken)
            compose.assertOn("Your hosts")
            compose.back()
            assertEquals(Place.Seen, page(host).place)
        }
    }

    @Test
    fun `a host that revoked the phone counts as the other one`() {
        shows(studio)
        draws(studio, "#ffffff")
        compose.runOnUiThread { hosts.knows(host("Mac", 8, stands = Stands.NotPaired)) }
        compose.waitForIdle()
        strip("Studio, Blue").assertIsDisplayed()
        assertEquals(STRIP, top(studio))
    }

    @Test
    fun `over a page of an older host, which says no look, it has the app's own colours`() {
        compose.runOnUiThread { hosts.knows(mac) }
        shows(studio)
        compose.runOnUiThread { page(studio).draws() }
        compose.waitForIdle()
        strip("Studio, Blue").assertIsDisplayed()
        assertEquals(DUSK, drawn()[1, 1])
        assertInk(Color.Black)
    }

    /** The colours of hosts are made for a light and for a dark background, and the page has its own. */
    @Test
    fun `it follows the page, dark or light, on a phone that is light`() {
        bothAreThere()
        assertEquals(Color.White, drawn()[1, 1])
        assertInk(Color.Black)
        assertEquals(Color(0xff347cee), dot())
        shows(studio)
        assertEquals(PLUM, drawn()[1, 1])
        assertInk(Color.White)
        assertEquals(Color(0xff456aeb), dot())
    }

    @Test
    @Config(qualifiers = "night")
    fun `it follows the page on a phone that is dark too`() {
        bothAreThere()
        assertInk(Color.Black)
        assertEquals(Color(0xff347cee), dot())
        shows(studio)
        assertInk(Color.White)
        assertEquals(Color(0xff456aeb), dot())
    }

    @Test
    fun `a name that is too long stays on one line, also with the largest text`() {
        val long = "A name that goes on for as long as any name of a host may be"
        compose.runOnUiThread { hosts.knows(mac) }
        RuntimeEnvironment.setFontScale(2f)
        compose.activityRule.scenario.recreate()
        shows(host(long, 7))
        draws(studio, "#ffffff")
        strip("$long, Blue").assertHeightIsEqualTo(STRIP.dp)
    }

    @Test
    fun `a host without a name is called that, and one that is renamed by its new name at once`() {
        compose.runOnUiThread { hosts.knows(mac) }
        shows(host("", 7))
        draws(studio, "#ffffff")
        strip("A host without a name, Blue").assertIsDisplayed()
        compose.runOnUiThread { hosts.knows(host("Attic", 7, HostColour.Green)) }
        compose.waitForIdle()
        strip("Attic, Green").assertIsDisplayed()
    }

    @Test
    fun `TalkBack says the name as the page comes, and what a press does`() {
        bothAreThere()
        for ((host, name) in listOf(studio to "Studio", mac to "Mac")) {
            shows(host)
            compose.onNode(pane(name)).assertExists()
            val said = strip("$name, Blue").fetchSemanticsNode().config
            assertEquals("open the list of hosts", said[SemanticsActions.OnClick].label)
            opensList()
            compose.onNode(pane(name)).assertDoesNotExist()
            compose.onNode(pane("Your hosts")).assertExists()
            assertEquals(NOT_READ_OUT, readOut(host))
            compose.back()
            compose.onNode(pane(name)).assertExists()
            assertEquals(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO, readOut(host))
        }
    }

    /** The app draws it, so whatever the page has open is beneath it. */
    @Test
    fun `over a page that has something open over all of itself the strip leads to the list`() {
        bothAreThere()
        page(mac).says(layers(1))
        compose.waitUntil { takesBack() }
        assertEquals(STRIP, top(mac))
        compose.pressSpoken("Mac, Blue")
        compose.assertOn("Your hosts")
        page(mac).told.clear()
        compose.back()
        assertEquals(Place.Seen, page(mac).place)
        assertTrue("Back was the list's", page(mac).told.none { (_, text) -> BACK in text })
        compose.back()
        compose.waitUntil { page(mac).told.any { (_, text) -> BACK in text } }
    }

    @Test
    @Config(qualifiers = "w568dp-h320dp-land")
    fun `with the keyboard up on a small phone on its side it is low, and wide as ever`() {
        bothAreThere()
        strip("Mac, Blue").assertHeightIsEqualTo(STRIP.dp)
        takes(keyboard = 180)
        val low = strip("Mac, Blue").assertHeightIsEqualTo(LOW.dp)
        assertEquals(568.dp, low.getUnclippedBoundsInRoot().width)
        assertEquals(LOW, top(mac))
        assertEquals(320 - 180 - LOW, height(mac))
        low.performTouchInput { down(topLeft.copy(x = 1f, y = height - 1f)).also { up() } }
        compose.waitForIdle()
        compose.assertOn("Your hosts")
        takes(keyboard = 0)
        compose.back()
        assertEquals(STRIP, top(mac))
    }

    @Test
    fun `a page that was opened anew says so until the OK, and for its own host alone`() {
        bothAreThere()
        val anew = "These screens were opened anew."
        line(anew).assertDoesNotExist()
        shows(attic)
        draws(attic, "#ffffff")
        line(anew).assertDoesNotExist()
        shows(studio)
        draws(studio, "#201828")
        line(anew).assertIsDisplayed()
        val before = top(studio)
        assertTrue("$before", before > STRIP)
        compose.press("OK")
        line(anew).assertDoesNotExist()
        assertEquals(STRIP, top(studio))
        assertEquals(room - STRIP, height(studio))
        shows(attic)
        line(anew).assertDoesNotExist()
    }

    /** Robolectric has no Keystore, as a phone whose own fails. */
    @Test
    fun `that the phone cannot keep what is typed is said until the OK, and once in a row`() {
        bothAreThere()
        val said = "The phone cannot keep what you type for now"
        line(said).assertDoesNotExist()
        types(mac, "Please")
        compose.waitUntil { isThere(said) }
        shows(studio)
        line(said).assertDoesNotExist()
        shows(mac)
        line(said).assertIsDisplayed()
        compose.press("OK")
        assertEquals(STRIP, top(mac))
        val failed = { ShadowLog.getLogsForTag("Swarmed").size }
        val before = failed()
        types(mac, "Please water")
        // As it goes to wait it is written at once.
        shows(studio)
        compose.waitUntil { failed() > before }
        shows(mac)
        line(said).assertDoesNotExist()
    }

    @Test
    fun `the same is said once the app missed a word of the page, until the OK or the next page`() {
        bothAreThere()
        val said = "The phone cannot keep what you type for now"
        repeat(2) {
            keeps { meets().missed() }
            line(said).assertIsDisplayed()
            compose.press("OK")
            line(said).assertDoesNotExist()
        }
        assertEquals(STRIP, top(mac))
        keeps { meets().missed() }
        line(said).assertIsDisplayed()
        keeps { meets() }
        line(said).assertDoesNotExist()
    }

    @Test
    fun `that text is held back is said until the OK, or until something else is typed there`() {
        bothAreThere()
        val said =
            "Text you typed before is not shown now. It is back the next time the app starts, " +
                "except where you type something else."
        val place = "1/message/12"
        keeps { meets().has(place, "Please") }
        // There is no Keystore here, which is said too.
        compose.waitUntil { isThere("The phone cannot keep") }
        compose.press("OK")
        val ends = listOf<(KeptDrafts.Hand) -> Unit>({ compose.press("OK") }, { it.has(place, "") })
        for (end in ends) {
            lateinit var page: KeptDrafts.Hand
            keeps {
                withholds()
                page = meets()
                page.takesOver()
            }
            line(said).assertIsDisplayed()
            shows(studio)
            line(said).assertDoesNotExist()
            shows(mac)
            line(said).assertIsDisplayed()
            end(page)
            compose.waitForIdle()
            line(said).assertDoesNotExist()
            assertEquals(STRIP, top(mac))
        }
    }

    @Test
    fun `that what was typed cannot be read any more is said until the OK, and then it goes`() {
        val folder = File(compose.activity.noBackupFilesDir, "pages/${PageFiles.nameOf(mac.id)}")
        val file = File(folder, "drafts-${sha256(mac.profile.toByteArray())}")
        assertTrue(folder.mkdirs())
        file.writeText("what no key opens")
        bothAreThere()
        val said = "Text that you had typed and not sent can no longer be read on this phone"
        line(said).assertIsDisplayed()
        assertTrue("the Keystore may only fail for now", file.exists())
        compose.press("OK")
        line(said).assertDoesNotExist()
        assertEquals(STRIP, top(mac))
        assertFalse(file.exists())
    }

    @Test
    fun `a host that may still list the phone is said above the page until the OK in the list`() {
        shows(studio)
        draws(studio, "#ffffff")
        removes(mac.id to true)
        assertPageHasAll()
        removes(mac.id to false)
        val said = "Rack 1 may still list this phone."
        assertTrue(top(studio) >= STRIP)
        val label =
            line(said)
                .assertIsDisplayed()
                .fetchSemanticsNode()
                .config[SemanticsActions.OnClick]
                .label
        assertEquals("open the list of hosts", label)
        compose.press(said)
        compose.assertOn("Your hosts")
        line("Settings → Remote access").assertIsDisplayed()
        compose.press("OK")
        compose.back()
        assertPageHasAll()
        assertEquals(listOf("is read"), hosts.log)
    }

    @Test
    fun `of several such hosts there is one line, and it goes with the last of them`() {
        shows(studio)
        draws(studio, "#ffffff")
        removes(mac.id to false, attic.id to false)
        val several = "Hosts that you unpaired may still list this phone."
        line(several).assertIsDisplayed()
        removes(mac.id to true, attic.id to false)
        line("Rack 2 may still list this phone.").assertIsDisplayed()
        line(several).assertDoesNotExist()
        removes()
        assertPageHasAll()
    }

    @Test
    fun `that the phone has no screen lock is said until the OK, with one host too`() {
        shows(studio)
        draws(studio, "#ffffff")
        theLock(isOn = true, hasScreenLock = true)
        assertPageHasAll()
        theLock(isOn = true, hasScreenLock = false)
        line(NO_SCREEN_LOCK).assertIsDisplayed()
        assertTrue(top(studio) >= STRIP)
        compose.press("OK")
        line(NO_SCREEN_LOCK).assertDoesNotExist()
        assertPageHasAll()
    }

    @Test
    fun `with several hosts it is below the strip, and above the page of each until the OK`() {
        bothAreThere()
        theLock(isOn = true, hasScreenLock = false)
        for (host in listOf(mac, studio)) {
            shows(host)
            val said = line(NO_SCREEN_LOCK).assertIsDisplayed().getUnclippedBoundsInRoot()
            assertTrue("${said.top}", said.top >= STRIP.dp)
            assertTrue(top(host) > STRIP)
        }
        compose.press("OK")
        for (host in listOf(mac, studio)) {
            shows(host)
            line(NO_SCREEN_LOCK).assertDoesNotExist()
            assertEquals(STRIP, top(host))
        }
    }

    @Test
    fun `whoever turned the lock off does not hear that there is no screen lock`() {
        shows(studio)
        draws(studio, "#ffffff")
        theLock(isOn = false, hasScreenLock = false)
        line(NO_SCREEN_LOCK).assertDoesNotExist()
        assertPageHasAll()
    }

    /** On a small phone with the largest text the two lines would have more than all of the window. */
    @Test
    @Config(qualifiers = "w320dp-h568dp-port")
    fun `the lines leave the page most of the room, and all of them can be scrolled to`() {
        RuntimeEnvironment.setFontScale(2f)
        compose.activityRule.scenario.recreate()
        bothAreThere()
        shows(attic)
        draws(attic, "#ffffff")
        shows(studio)
        draws(studio, "#201828")
        removes(HostId(ByteArray(32) { 3 }) to false)
        val taken = top(studio) - strip("Studio, Blue").getUnclippedBoundsInRoot().height.value
        assertTrue("$taken of $room", taken > room / 4 && taken <= room * 0.4f + 1)
        compose.onNodeWithText("OK").performScrollTo().assertIsDisplayed()
        line("Rack 1 may still").performScrollTo().assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w568dp-h320dp-land")
    fun `while the room is short the lines wait, and they come back with it`() {
        bothAreThere()
        removes(attic.id to false)
        val said = "Rack 1 may still list this phone."
        line(said).assertIsDisplayed()
        takes(keyboard = 180)
        line(said).assertIsNotDisplayed()
        assertEquals(LOW, top(mac))
        takes(keyboard = 0)
        line(said).assertIsDisplayed()
    }

    /** All hosts that there are can be ahead of the pages. */
    @Test
    fun `the page of a host that has left the list has its own name above it, and no other`() {
        bothAreThere()
        val page = checkNotNull(compose.app.pages.alive.value.shown)
        val running = checkNotNull(compose.app.running.value)
        val shown = mutableStateOf<HostPage?>(page)
        for (left in listOf(listOf(studio), listOf(studio, attic), emptyList())) {
            hosts.all.value = left
            shown.value = page
            compose.draw {
                val now = shown.value
                AbovePage(running, compose.app.shares, now, Color.White, isSeen = now != null)
            }
            val isThere = left.isNotEmpty()
            assertEquals(if (isThere) listOf("Mac, Blue") else emptyList(), called())
            // The page that waits keeps its room, with nothing in it.
            shown.value = null
            compose.waitForIdle()
            assertEquals(emptyList<String>(), called())
            val strip = drawn().let { seen -> (0 until STRIP.toInt()).map { seen[26, it] } }
            assertEquals("nothing is drawn there", 1, strip.distinct().size)
        }
    }

    /** Its page is not taken out of its place, nor made another size, for what nobody sees. */
    @Test
    fun `a page that waits keeps its size while no page is shown`() {
        bothAreThere()
        val before = height(mac)
        compose.runOnUiThread { hosts.shown.value = Shown.KeyUnreadable(studio) }
        compose.waitForIdle()
        assertEquals(before, height(mac))
        strip("Mac, Blue").assertDoesNotExist()
    }

    private fun bothAreThere() {
        shows(studio)
        draws(studio, "#201828")
        shows(mac)
        draws(mac, "#ffffff")
    }

    private fun theLock(
        isOn: Boolean,
        hasScreenLock: Boolean,
    ) {
        val switch = compose.app.lock.switch
        compose.runOnUiThread {
            switch.turns(isOn)
            switch.hears(hasScreenLock)
        }
        compose.waitForIdle()
    }

    /** These are left of what the user removed, each with whether it is being asked, by another name. */
    private fun removes(vararg hosts: Pair<HostId, Boolean>) {
        this.hosts.gone.value =
            hosts.mapIndexed { index, (id, isAsked) ->
                RemovedHost(id, "Rack ${index + 1}", HostColour.Green, isAsked)
            }
        compose.waitForIdle()
    }

    /** The hosts that are called by their name and colour. */
    private fun called(): List<String> =
        compose
            .onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ContentDescription))
            .fetchSemanticsNodes()
            .flatMap { it.config[SemanticsProperties.ContentDescription] }

    private fun strip(spoken: String) = compose.onNodeWithContentDescription(spoken)

    private fun line(words: String) = compose.onNodeWithText(words, substring = true)

    private fun isThere(words: String): Boolean =
        compose
            .onAllNodesWithText(words, substring = true)
            .fetchSemanticsNodes()
            .isNotEmpty()

    private fun types(
        host: KnownHost,
        text: String,
    ) = page(host).says(ScriptedPage.draft("1/message/12", text))

    /** What the app keeps of the page that is shown, which its messages lead to elsewhere. */
    private fun keeps(does: KeptDrafts.() -> Unit) {
        val shown = checkNotNull(compose.app.pages.alive.value.shown)
        compose.runOnUiThread { shown.ui.drafts.does() }
        compose.waitForIdle()
    }

    private fun pane(title: String) =
        SemanticsMatcher.expectValue(SemanticsProperties.PaneTitle, title)

    private fun assertPageHasAll() {
        assertEquals(0f, top(studio))
        assertEquals(room, height(studio))
    }

    /** What the name is written in: nothing else in the strip is as light or as dark. */
    private fun assertInk(ink: Color) {
        val seen = drawn()
        val strip = (0 until STRIP.toInt()).flatMap { y -> (40 until 200).map { seen[it, y] } }
        val other = if (ink == Color.Black) Color.White else Color.Black
        assertTrue("$ink", ink in strip)
        assertTrue("$other", other !in strip || other == strip.first())
    }

    /** The host's own colour, in the middle of its dot. */
    private fun dot(): Color = drawn()[26, STRIP.toInt() / 2]

    private companion object {
        const val STRIP = 48f
        const val LOW = 32f
        const val NO_SCREEN_LOCK =
            "This phone has no screen lock. Anyone who holds it can use your hosts."
        const val BACK = """"back""""
        val DUSK = Color(0xfff1e8ee)
    }
}
