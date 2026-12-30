package dev.kauneckas.swarmed.pairing

import android.content.ClipData
import android.view.ViewGroup
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.SemanticsProperties.VerticalScrollAxisRange
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasAnyChild
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.core.net.toUri
import androidx.core.view.descendants
import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.back
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.clipboard
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.paste
import dev.kauneckas.swarmed.press
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import dev.kauneckas.swarmed.text
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** A pairing as the user sees it, from the code to the host's name. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class PairingScreensTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val hosts get() = compose.app.hosts
    private val scanner get() = compose.app.scanner

    @Test
    fun `a pasted code leads to the number, and the yes to the host's name and colour`() {
        field("This phone's name").performTextReplacement("My phone")
        compose.paste(A_CODE)
        compose.assertOn("Calling the host")

        val pairing = asked()
        compose.assertOn("Compare the number")
        compose.onNodeWithText("4815").assertIsDisplayed()
        compose.onNodeWithText("The host calls itself “Studio”.", substring = true).assertExists()

        pairing.answer.complete(Paired.Yes)
        compose.waitForIdle()
        compose.assertOn("This phone is paired")
        field("The host's name").performTextReplacement("Attic")
        colour("Green").performScrollTo().performClick()
        compose.press("Done")

        assertEquals("pair as My phone", hosts.log[1])
        assertEquals("Attic", hosts.described?.name)
        assertEquals(HostColour.Green, hosts.described?.colour)
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `the number says what to do if the host shows another one, and what if it shows none`() {
        compose.paste(A_CODE)
        asked()
        for (told in listOf(
            "If it shows another, say no there: then somebody else has used the code.",
            "If it shows none, press Stop here: then this phone called another host.",
        )) {
            compose.onNodeWithText(told, substring = true).assertExists()
        }
        assertEquals(listOf("Stop"), compose.buttons().map { it.text() })
    }

    @Test
    fun `scanning says that it opens the camera, and says when nothing was scanned`() {
        val none = "No code was scanned."
        compose.onNodeWithText(none).assertDoesNotExist()
        val before = place("Scan a code")
        compose.press("Scan a code")
        compose.onNode(hasStateDescription("Opening the camera")).assertExists()

        scanner.says(Scanned.GivenUp)
        compose.waitForIdle()
        compose.onNode(hasStateDescription("Opening the camera")).assertDoesNotExist()
        compose.onNodeWithText(none).assertIsDisplayed()
        assertEquals(before, place("Scan a code"))
    }

    @Test
    fun `while Google's scanner is awaited a code can be pasted`() {
        waitForScanner()
        compose.assertOn("Waiting for Google's scanner")
        compose.paste(A_CODE)
        compose.assertOn("Calling the host")
    }

    @Test
    fun `the clipboard is read when Paste is pressed, takes text alone, and is never written`() {
        compose.clipboard.setPrimaryClip(ClipData.newPlainText("", A_CODE))
        compose.waitForIdle()
        assertNull("a code in it does nothing by itself", compose.app.pairer.step.value)

        compose.clipboard.clearPrimaryClip()
        compose.press("Paste a code")
        compose.assertOn("There is nothing to paste")

        val picture = ClipData.newRawUri("", "content://pictures/1".toUri())
        compose.clipboard.setPrimaryClip(picture)
        compose.press("Paste a code")
        compose.assertOn("There is no text to paste")

        compose.paste("a shopping list")
        compose.assertOn("This is no pairing code")

        compose.paste(A_CODE)
        asked()
        compose.back()
        val now =
            compose.clipboard.primaryClip
                ?.getItemAt(0)
                ?.text
        assertEquals("the last that the test put there", A_CODE, now)
    }

    @Test
    fun `turning the phone and leaving the app change nothing at any stage`() {
        assertStays("Pair with a host")
        waitForScanner()
        assertStays("Waiting for Google's scanner")
        compose.paste(A_CODE)
        assertStays("Calling the host")
        val pairing = asked()
        assertStays("Compare the number")
        pairing.answer.complete(PairFailed.Refused)
        compose.waitForIdle()
        assertStays("The host said no")
        assertEquals(listOf("ready", "pair as robolectric", "number came"), hosts.log.take(3))
        // It calls at once each time that the user is back, and that is all.
        assertEquals(
            "one pairing, ended once",
            listOf("close", "failed: Refused"),
            hosts.log.drop(3).filter { it != "try now" },
        )
    }

    @Test
    fun `what the user chooses for a host outlives turning the phone and leaving the app`() {
        named()
        field("The host's name").performTextReplacement("Attic")
        colour("Berry").performScrollTo().performClick()
        assertStays("This phone is paired")
        field("The host's name").assert(hasText("Attic"))
        colour("Berry").assertIsSelected()
    }

    @Test
    fun `the number and the yes come while the user is in another app`() {
        compose.paste(A_CODE)
        val scenario = compose.activityRule.scenario
        scenario.moveToState(Lifecycle.State.CREATED)
        val pairing = hosts.asks()
        scenario.moveToState(Lifecycle.State.RESUMED)
        compose.assertOn("Compare the number")

        scenario.moveToState(Lifecycle.State.CREATED)
        pairing.answer.complete(Paired.Yes)
        scenario.moveToState(Lifecycle.State.RESUMED)
        compose.assertOn("This phone is paired")
    }

    @Test
    fun `Back while the camera opens, or is waited for, leaves nothing running`() {
        compose.press("Scan a code")
        compose.back()
        scanner.says(Scanned.Text(A_CODE))
        compose.waitForIdle()
        compose.assertOn("Pair with a host")

        waitForScanner()
        val scans = scanner.scans
        compose.back()
        compose.assertOn("Pair with a host")
        compose.mainClock.advanceTimeBy(A_LONG_TIME)
        assertEquals(scans, scanner.scans)
        assertEquals("nobody was called", emptyList<String>(), hosts.log)
    }

    @Test
    fun `Back and Stop while the host is called end the call`() {
        for (leave in listOf({ compose.back() }, { compose.press("Stop") })) {
            hosts.log.clear()
            hosts.hears = CompletableDeferred()
            compose.paste(A_CODE)
            leave()
            compose.assertOn("Pair with a host")
            assertEquals(ENDED, hosts.log.takeLast(2))
        }
    }

    @Test
    fun `Back and Stop while the number shows end the pairing, and say what to answer there`() {
        for (leave in listOf({ compose.back() }, { compose.press("Stop") })) {
            hosts.log.clear()
            hosts.hears = CompletableDeferred()
            compose.paste(A_CODE)
            asked()
            leave()
            compose.assertOn("You stopped the pairing")
            compose.onNodeWithText("say no on the host", substring = true).assertExists()
            assertEquals(listOf("end") + ENDED, hosts.log.takeLast(3))
            compose.back()
            compose.assertOn("Pair with a host")
        }
    }

    @Test
    fun `Back while naming keeps what was typed and chosen, as Done does`() {
        named()
        field("The host's name").performTextReplacement("Attic")
        colour("Green").performScrollTo().performClick()
        compose.back()
        compose.assertOn("Pair with a host")
        assertEquals("Attic", hosts.described?.name)
        assertEquals(HostColour.Green, hosts.described?.colour)
    }

    @Test
    fun `Back while naming says that nothing can be kept, and leaves the second time`() {
        named()
        hosts.keeps = false
        compose.back()
        compose.assertOn("This phone is paired")
        compose.onNodeWithText("It was not kept. Try again.").assertExists()
        compose.back()
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `the screen stays on while something is awaited that ends by itself, and only then`() {
        assertFalse(staysOn())
        waitForScanner()
        assertTrue("the scanner", staysOn())
        compose.paste(A_CODE)
        assertTrue("the host", staysOn())
        val pairing = asked()
        assertTrue("the answer to the number", staysOn())
        pairing.answer.complete(Paired.Yes)
        compose.waitForIdle()
        assertFalse("naming", staysOn())
    }

    @Test
    fun `TalkBack reads the number digit by digit`() {
        compose.paste(A_CODE)
        asked()
        // On the text itself: around it, TalkBack could come to the text as well.
        compose
            .onNodeWithContentDescription("Number 4, 8, 1, 5", useUnmergedTree = true)
            .assertIsDisplayed()
            .assertTextEquals("4815")
    }

    @Test
    fun `each colour is one of a choice, and has a word`() {
        named()
        for (word in listOf("Blue", "Green", "Violet", "Berry", "Grey")) {
            colour(word).performScrollTo().performClick()
            colour(word).assertIsSelected()
            compose.onNodeWithText(word).assertExists()
        }
    }

    @Test
    fun `a host that is to look like another one is told of, in its own place, and not refused`() {
        val alike = "Another host has this name and this colour already."
        val other = HostId(ByteArray(32) { 1 })
        hosts.knows(KnownHost(other, "Studio", HostColour.Blue, Stands.Paired))
        named()
        compose.onNodeWithText(alike).performScrollTo().assertIsDisplayed()
        val words = compose.onNode(hasScrollAction() and hasAnyChild(isHeading()))
        val room = { words.fetchSemanticsNode().config[VerticalScrollAxisRange].maxValue() }
        val before = room()
        colour("Green").performScrollTo().performClick()
        compose.onNodeWithText(alike).assertDoesNotExist()
        assertEquals(before, room())
        colour("Blue").performScrollTo().performClick()
        compose.onNodeWithText(alike).assertExists()
        compose.press("Done")
        compose.assertOn("Pair with a host")
        assertEquals("Studio", hosts.described?.name)
    }

    @Test
    fun `a host without a name is called so, and one that hides its name is not believed`() {
        compose.paste(A_CODE)
        val pairing = asked(hostName = "\u202e\u200b \n")
        compose.onNodeWithText("The host has no name.", substring = true).assertExists()
        pairing.answer.complete(Paired.Yes)
        compose.waitForIdle()
        field("The host's name").performTextReplacement("")
        compose.onNodeWithText("A host without a name").assertIsDisplayed()
    }

    @Test
    fun `a name that was not kept says so, and stays to be kept`() {
        named()
        hosts.keeps = false
        val before = place("The host's colour")
        compose.press("Done")
        compose.assertOn("This phone is paired")
        compose.onNodeWithText("It was not kept. Try again.").assertExists()
        assertEquals(before, place("The host's colour"))
        hosts.keeps = true
        compose.press("Done")
        compose.assertOn("Pair with a host")
    }

    @Test
    @Config(qualifiers = "w320dp-h480dp")
    fun `an ending that follows another begins at its top`() {
        RuntimeEnvironment.setFontScale(2f)
        compose.activityRule.scenario.recreate()
        compose.paste("a shopping list")
        // The page around the words scrolls only where the buttons are too high.
        val words = compose.onAllNodes(hasScrollAction()).onLast()
        repeat(2) { words.performTouchInput { swipeUp() } }
        compose.onNode(isHeading()).assertIsNotDisplayed()
        // As long as the first, or it could not be out of sight.
        compose.paste("another shopping list")
        compose.assertOn("This is no pairing code")
    }

    private fun staysOn(): Boolean {
        val shown = compose.activity.window.decorView as ViewGroup
        return shown.descendants.any { it.keepScreenOn }
    }

    private fun waitForScanner() {
        scanner.comes = CompletableDeferred()
        scanner.says(Scanned.NotThere)
        compose.press("Scan a code")
    }

    private fun asked(hostName: String = "Studio"): ScriptedPairing =
        hosts.asks(hostName = hostName).also { compose.waitForIdle() }

    /** Gets as far as the host's name. */
    private fun named() {
        compose.paste(A_CODE)
        asked().answer.complete(Paired.Yes)
        compose.waitForIdle()
    }

    private fun assertStays(heading: String) {
        compose.assertOn(heading)
        for (turned in listOf("+land", "+port")) {
            RuntimeEnvironment.setQualifiers(turned)
            compose.activityRule.scenario.recreate()
            compose.assertOn(heading)
        }
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.assertOn(heading)
    }

    private fun field(label: String) = compose.onNode(hasSetTextAction() and hasText(label))

    private fun colour(word: String) =
        compose.onNode(
            SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.RadioButton) and
                hasContentDescription(word),
        )

    private fun place(text: String) =
        compose.onNodeWithText(text).fetchSemanticsNode().positionInRoot

    private companion object {
        val ENDED = listOf("close", "failed: Stopped")
        const val A_LONG_TIME = 600_000L
    }
}
