package dev.kauneckas.swarmed.share

import android.net.Uri
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithText
import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.lock.provesInTheDialog
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.paragraphs
import dev.kauneckas.swarmed.passes
import dev.kauneckas.swarmed.paste
import dev.kauneckas.swarmed.press
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.minutes

/** What the app itself says of a share, wherever the user is in it. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h891dp-port-notnight-mdpi")
internal class ShareOnScreenTest : ShowsHosts() {
    private val shares get() = compose.app.shares

    private fun comes(
        text: String? = "Water the roses",
        vararg images: Uri,
    ) {
        val taking =
            compose.runOnUiThread { shares.comes(Shares.Came(text, images.toList())) }
        // Images are read on threads of their own.
        compose.waitUntil {
            compose.waitForIdle()
            taking.isCompleted
        }
    }

    private fun pageIsSeen() {
        shows(studio)
        draws(studio, colour = "#201828")
        assertEquals(Place.Seen, page(studio).place)
    }

    private fun line() = compose.onNodeWithText(LINE)

    private fun assertSaysNothingOfIt() {
        line().assertDoesNotExist()
        compose.onNodeWithText("roses", substring = true).assertDoesNotExist()
        compose.onNodeWithText("shared", substring = true).assertDoesNotExist()
    }

    @Test
    fun `over a page a line says that it waits, and leads to a screen with a way to drop it`() {
        pageIsSeen()
        val before = top(studio)
        assertSaysNothingOfIt()
        comes()
        line().assertIsDisplayed()
        assertEquals("the page stays, below it", Place.Seen, page(studio).place)
        assertTrue(top(studio) > before)

        compose.press("More")
        compose.assertOn("Something was shared from another app")
        assertEquals(Place.Behind, page(studio).place)
        assertTrue("What waits: a text." in compose.paragraphs())
        compose.onNodeWithText("roses", substring = true).assertDoesNotExist()
        compose.press("Back")
        assertEquals(Place.Seen, page(studio).place)

        compose.press("More")
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
        compose.press("More")
        compose.press("Drop it")
        assertEquals(Place.Seen, page(studio).place)
        assertSaysNothingOfIt()
        assertEquals(before, top(studio))
        assertNull(shares.waiting.value.first)
    }

    /** What the page was told of shares, by the kind of message. */
    private fun told() =
        page(studio)
            .told
            .map { JSONObject(it.second).getString("type") }
            .filter { it.startsWith("share") }

    private fun says(text: String) {
        val before = told().size
        page(studio).says(text)
        // The app reads it on a thread of its own.
        compose.waitUntil {
            compose.waitForIdle()
            told().size > before || shares.placing.now.value == null
        }
    }

    @Test
    fun `over a page that knows shares the line has the page ask, until it puts it somewhere`() {
        shows(studio)
        compose.runOnUiThread {
            page(studio).loads()
            page(studio).says(ScriptedView.HELLO)
            page(studio).says("""{"type":"shares"}""")
            page(studio).drew.value =
                checkNotNull(page(studio).says(ScriptedView.layers(0)))
        }
        compose.waitUntil {
            compose.waitForIdle()
            page(studio).place == Place.Seen
        }
        comes()
        compose.waitUntil { told().size == 1 }
        compose.onNodeWithText("More").assertDoesNotExist()
        says("""{"type":"share-later","share":1}""")
        compose.press("Place it")
        compose.waitUntil { told().size == 2 }
        assertEquals(Place.Seen, page(studio).place)

        says("""{"type":"share-take","share":1}""")
        compose.waitUntil { told() == listOf("share", "share", "share-content") }
        compose.waitForIdle()
        line().assertDoesNotExist()
        comes("the second")
        assertEquals("nothing is asked meanwhile", Place.Seen, page(studio).place)
        says("""{"type":"share-later","share":1}""")
        compose.waitUntil { shares.placing.now.value == null }
        compose.assertOn("Replace what waits?")
        compose.press("Keep the first")
        opensList()
        compose.press("More")
        assertTrue(
            compose.paragraphs().any {
                it == "On the host's screens you can choose where it goes."
            },
        )
    }

    @Test
    fun `over the page of an older host the app says what helps`() {
        pageIsSeen()
        comes()
        compose.press("More")
        val says = "This host's Swarmed does not know sharing. Update Swarmed there."
        assertTrue(says in compose.paragraphs())
        assertEquals("the page hears nothing", emptyList<String>(), told())
    }

    /** Another app can do it without the user, who is not to be told that it was them. */
    @Test
    fun `nowhere is it said that the user shared it, but that another app can`() {
        comes()
        comes("another")
        val asked = compose.paragraphs()
        assertTrue(
            "$asked",
            asked.any { "an app on this phone can share something by itself" in it },
        )
        compose.press("Keep the first")
        compose.press("More")
        val waits = compose.paragraphs()
        assertTrue("$waits", waits.any { "If that was not you, drop it" in it })
        assertTrue((asked + waits).none { "you shared" in it.lowercase() })
    }

    /** Also those that only a phone without room, or without its key, shows. */
    @Test
    fun `no text about a share takes it for the user's own doing`() {
        val texts =
            R.string::class.java.fields
                .filter { it.name.startsWith("share_") }
                .map { compose.app.getString(it.getInt(null)) }
        assertTrue("${texts.size}", texts.size > 20)
        val theirs =
            Regex("""you(\S* \S+)? shared?|(^|\. |, )(then )?share it""", RegexOption.IGNORE_CASE)
        assertEquals(emptyList<String>(), texts.filter { theirs in it })
    }

    @Test
    fun `without a host the line is on the app's first screen, and what helps is said`() {
        compose.app.hosts.shown.value = Shown.Nobody
        comes()
        line().assertIsDisplayed()
        compose.press("More")
        assertTrue(compose.paragraphs().any { "Pair this phone with a host first" in it })
        compose.press("Back")
        compose.onNodeWithText("Paste a code").assertIsDisplayed()
    }

    @Test
    fun `it is over the list of hosts too`() {
        pageIsSeen()
        opensList()
        comes()
        line().assertIsDisplayed()
        compose.assertOn("Your hosts")
        compose.press("More")
        compose.press("Back")
        compose.assertOn("Your hosts")
    }

    @Test
    fun `a pairing that goes on stays as it is, and the question follows it`() {
        compose.app.hosts.shown.value = Shown.Nobody
        comes("the first")
        compose.paste(A_CODE)
        val step = compose.app.pairer.step.value
        val before = compose.paragraphs()
        assertTrue(before.none { "shared" in it })
        comes("the second")
        comes(null)
        assertEquals(before, compose.paragraphs())
        assertEquals(step, compose.app.pairer.step.value)
        compose.back()
        compose.assertOn("Nothing was taken")
        compose.press("OK")
        compose.assertOn("Replace what waits?")
        compose.press("Replace")
        line().assertIsDisplayed()
    }

    @Test
    fun `a second one has the app ask, and each answer does what it says`() {
        pageIsSeen()
        comes("the first")
        comes(null, compose.app.others.shares("image", "a picture".toByteArray()))
        compose.assertOn("Replace what waits?")
        val words = compose.paragraphs()
        assertTrue("$words", "Something else was shared from another app: an image." in words)
        assertTrue("$words", words.any { it.startsWith("What waits from before: a text.") })
        compose.press("Keep the first")
        assertEquals(
            1L,
            shares.waiting.value.first
                ?.number,
        )
        assertEquals(Place.Seen, page(studio).place)

        comes("the third")
        compose.press("Replace")
        assertEquals(
            3L,
            shares.waiting.value.first
                ?.number,
        )
        assertNull(shares.waiting.value.next)
        line().assertIsDisplayed()
    }

    @Test
    fun `whoever turns away from the question is asked again by More, and by the next one`() {
        pageIsSeen()
        comes("the first")
        comes("the second")
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
        compose.press("More")
        compose.assertOn("Replace what waits?")
        compose.back()
        comes("the third")
        compose.press("OK")
        compose.assertOn("Replace what waits?")
        compose.press("Replace")
        assertEquals(
            3L,
            shares.waiting.value.first
                ?.number,
        )
    }

    @Test
    fun `what was left out is said once, and again under More`() {
        pageIsSeen()
        val broken = compose.app.others.shares("broken") { null }
        val images = List(21) { compose.app.others.shares("$it", "a picture".toByteArray()) }
        comes("a".repeat(LONGEST_TEXT + 1), broken, *images.toTypedArray())
        compose.assertOn("Not everything was taken")
        val missed =
            listOf(
                "The text was left out, since it is longer than 20,000 characters.",
                "Images left out, since 20 are the most at once: 2.",
                "Images that could not be read: 1.",
                "If the other app was still loading them, sharing them again later can help.",
            )
        assertEquals(missed, compose.paragraphs().filter { it in missed })
        compose.press("OK")
        assertEquals(Place.Seen, page(studio).place)
        compose.press("More")
        assertEquals(missed, compose.paragraphs().filter { it in missed })
        assertTrue("What waits: 19 images." in compose.paragraphs())
    }

    @Test
    fun `what a newer one took the place of, or kept from being read, is said`() {
        pageIsSeen()
        val others = "Something else that was shared just before was not kept, or only in part."
        comes("the first")
        comes("the second")
        compose.back()
        comes("the third")
        compose.assertOn("Not everything was taken")
        assertTrue(others in compose.paragraphs())
        compose.press("OK")
        compose.assertOn("Replace what waits?")
        compose.press("Replace")

        comes(null)
        comes(null)
        compose.assertOn("Nothing was taken")
        val said = compose.paragraphs()
        assertTrue("$said", others in said && said.any { "no other files" in it })
        compose.press("OK")
        assertEquals(Place.Seen, page(studio).place)
    }

    @Test
    fun `where nothing is left, that and what the app takes is said`() {
        pageIsSeen()
        comes(null)
        compose.assertOn("Nothing was taken")
        compose.onNodeWithText("no other files", substring = true).assertIsDisplayed()
        compose.back()
        assertEquals(Place.Seen, page(studio).place)
        assertSaysNothingOfIt()
    }

    /** It comes in all the same, since what was shared can be read only now. */
    @Test
    fun `while the app is locked nothing is said of it, and the page asks nothing`() {
        pageIsSeen()
        compose.runOnUiThread { compose.app.lock.turnOn() }
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.passes(6.minutes)
        comes("the first")
        comes("the second")
        comes(null)
        assertFalse(compose.app.lock.inUse.value)
        assertEquals(
            2L,
            shares.waiting.value.next
                ?.number,
        )
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
        compose.assertOn("Swarmed is locked")
        val said = compose.paragraphs()
        assertTrue("$said", said.none { "shared" in it || "Replace" in it || "taken" in it })
        provesInTheDialog()
        compose.waitForIdle()
        compose.assertOn("Nothing was taken")
        compose.press("OK")
        compose.assertOn("Replace what waits?")
    }

    @Test
    fun `it stays as its host is unpaired, and the app says that it waits`() {
        pageIsSeen()
        comes()
        compose.runOnUiThread { hosts.kept.value -= studio.id }
        compose.app.hosts.shown.value = Shown.Nobody
        compose.waitForIdle()
        line().assertIsDisplayed()
        assertEquals(
            1L,
            shares.waiting.value.first
                ?.number,
        )
    }

    private companion object {
        const val LINE = "Something was shared from another app, and waits."
    }
}
