package dev.kauneckas.swarmed.list

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.PageBehind
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.paragraphs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The line below the list with what the shown host's page says that a newer app would add. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight")
class NewerLineTest : ShowsHosts() {
    private val gone = RemovedHost(attic.id, "Attic", HostColour.Green, isAsked = false)

    private fun lines() = compose.paragraphs().filter { WOULD_ADD in it }

    /**
     * The page of this [host] says so, which is read on a thread of its own, one thing after the other. So
     * it was read once the layer is there that the page has after it. That one has to be gone again too:
     * the next time it would else be taken for the new one, before anything new was read.
     */
    private fun says(
        host: KnownHost,
        vararg newer: String,
    ) {
        val page = page(host)
        page.says("""{"type":"newer","text":"${newer.joinToString("\\n")}"}""")
        for (open in listOf(1, 0)) {
            page.says("""{"type":"layers","open":$open}""")
            compose.waitUntil {
                page.loads.speaking.value
                    ?.takesBack
                    ?.value == (open > 0)
            }
        }
        compose.waitForIdle()
    }

    private fun bothAreThere() {
        shows(mac)
        draws(mac, "#ffffff")
        shows(studio)
        draws(studio, "#201828")
        hosts.gone.value = listOf(gone)
        opensList()
    }

    @Test
    fun `it is the last below all rows, says whose words these are, and moves nothing`() {
        bothAreThere()
        val before = compose.places()
        assertEquals(emptyList<String>(), lines())
        says(studio, "Photos in a message", "Agents' views and MCP apps")
        val line = "Studio$WOULD_ADD Photos in a message, Agents' views and MCP apps"
        assertEquals(listOf(line), lines())
        assertEquals(before, compose.places())
        val paragraphs = compose.paragraphs()
        val removed = paragraphs.indexOfFirst { it.startsWith("Attic may still list this phone") }
        assertTrue("$paragraphs", removed in 0 until paragraphs.indexOf(line))

        val node = compose.onNodeWithText(line)
        node.assertHasNoClickAction()
        node.assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.LiveRegion))

        says(studio, "")
        assertEquals(emptyList<String>(), lines())
        assertEquals(before, compose.places())
    }

    @Test
    fun `it is of the host that is shown alone, and goes as another one is`() {
        bothAreThere()
        says(studio, "Photos in a message")
        assertEquals(1, lines().size)
        shows(mac)
        opensList()
        assertEquals(emptyList<String>(), lines())
        says(mac, "A better list")
        assertEquals(listOf("Mac$WOULD_ADD A better list"), lines())
    }

    /** As in the moment between another host being shown and its page being there. */
    @Test
    fun `the words of one host's page never stand under the name of another`() {
        hosts.all.value = listOf(mac, studio)
        val app = compose.app
        val running = Running(app.hosts, app.pairer, app.pages, app.list, app.lock)
        for ((of, count) in listOf(mac to 0, studio to 1)) {
            compose.draw {
                val page = PageBehind(host = of.id, newer = listOf("Photos"))
                ListScreens(running, on(studio), Network.There(1), page)
            }
            assertEquals(count, lines().size)
        }
    }

    @Test
    fun `no address gets there, and without anything else there is no line`() {
        bothAreThere()
        says(studio, "https://get.example", "get.example", "<b>New</b>")
        assertEquals(emptyList<String>(), lines())
        says(studio, "https://get.example", "Photos", "me@get.example")
        assertEquals(listOf("Studio$WOULD_ADD Photos"), lines())
    }

    @Test
    fun `what is written from the right changes the order of nothing beside it`() {
        val hebrew = host("\u05de\u05d7\u05e9\u05d1", 7)
        shows(hebrew)
        draws(hebrew, "#201828")
        opensList()
        says(hebrew, "\u05ea\u05de\u05d5\u05e0\u05d5\u05ea", "Photos", "\u0635\u0648\u0631")
        val line = lines().single()
        for (words in listOf(
            hebrew.name,
            "\u05ea\u05de\u05d5\u05e0\u05d5\u05ea",
            "\u0635\u0648\u0631",
        )) {
            // From the right within these two signs, and from the left again after them.
            assertTrue(line, "\u202b$words\u202c\u200e" in line)
        }
        assertTrue(line, WOULD_ADD in line && ", Photos, " in line)
    }

    private companion object {
        const val WOULD_ADD = " says that a newer app would add:"
    }
}
