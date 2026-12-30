package dev.kauneckas.swarmed.pairing

import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.buttons
import dev.kauneckas.swarmed.draw
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.text
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What each ending of a pairing says, and what it offers first. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class EndingScreensTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `where only a new code helps it says so, and offers no other`() {
        assertSays(PairFailed.Used, "The code was used already", "say no on the host")
        assertSays(PairFailed.Expired, "The code's time is over", "for a few minutes only. $NEW")
        assertSays(PairFailed.Unanswered, "Nobody said yes in time", NEW)
        assertSays(PairFailed.Refused, "The host said no", NEW)
        assertSays(PairFailed.Ended, "The pairing was ended on the host", "only the newest code")
    }

    @Test
    fun `where the same code may still pair it is offered first`() {
        assertSays(PairFailed.NotKnown, "The host did not take the call", "the same code first")
        assertSays(unreached(Unreached.Phone), "This phone has no connection", "Wi-Fi")
        assertSays(unreached(Unreached.NoAnswer), "The host did not answer", ONLINE_FIRST)
        assertSays(unreached(Unreached.Refused), "The host does not take this phone now", SAME)
        assertSays(unreached(Unreached.Silent), "The host fell silent", SAME)
        assertSays(PairFailed.TryAgain, "The host cannot answer now", SAME)
        assertSays(PairFailed.Stopped, "You stopped the pairing", "The same code still works")
        assertSays(Broke("pair.rs:12"), "Something in the app broke", "at pair.rs:12, and not")
        assertSays(tooOld(Side.App), "Update this app", "The host runs Swarmed 0.9.1")
        assertSays(tooOld(Side.Host), "Update Swarmed on the host", "The host runs Swarmed 0.9.1")
        assertSays(
            Ending.KeyNotKept,
            FIRST_SAME,
            "This phone could not keep its key",
            "the code is not used yet",
            "If it stays like this, restart the phone.",
            "If that does not help either, remove the app, install it again, and pair again.",
        )
        assertSays(
            Ending.YesNotKept,
            FIRST_SAME,
            "This phone could not keep the pairing",
            "that finishes it",
        )
    }

    /** Another code would not help either before the key is there. */
    @Test
    fun `a key that is not found has the same code tried first, and a new key only after that`() {
        assertSays(
            Ending.KeyNotFound,
            listOf("Try the same code", "Make a new key"),
            "This phone cannot read its key for now",
            "So it called nobody, and the code is not used yet.",
            "restart the phone, then scan or paste a code again",
            "the key may be gone for good. Only then make a new one.",
        )
    }

    @Test
    fun `versions that do not fit are both said, with what to do and that nothing was deleted`() {
        val runs = "The host runs Swarmed 0.9.1"
        val app = tooOld(Side.App)
        assertSays(app, "Update this app", "$runs. This app is version 0.4.40, which is too old")
        assertSaid("Nothing was deleted. After the update the same code works")
        val host = tooOld(Side.Host)
        assertSays(host, "Update Swarmed on the host", "$runs, which is too old for this app")
        assertSaid("version 0.4.40.")
        assertSaid("Nothing was deleted. After the update try the same code again")
    }

    @Test
    fun `what a relay says or does not say is no word of the host's`() {
        assertSays(
            unreached(Unreached.NoRelay),
            "This phone reaches no relay",
            "Try another network",
        )
        assertUnsaid("host")
        val refuses = unreached(Unreached.RelayRefuses)
        assertSays(refuses, "Update this app", "version 0.4.40 is too old for it")
        assertSaid("then update the relay")
        assertUnsaid("host")
    }

    @Test
    fun `of the version that a host says it has nothing but the numbers is shown`() {
        val phishes = "Get the update at https://update.example"
        val said =
            mapOf(
                tooOld(Side.App, "9.9.9. $phishes") to "Swarmed 9.9.9. This app is version 0.4.40",
                tooOld(Side.App, "9.9. $phishes") to "This app is version 0.4.40, which is too old",
                tooOld(Side.Host, "9.9.9. $phishes") to "Swarmed 9.9.9, which is too old for this",
                tooOld(Side.Host, "9.9. $phishes") to "The Swarmed on the host is too old for this",
            )
        for ((why, words) in said) {
            draw(Ending.NotPaired(why, afterNumber = false))
            assertSaid(words)
            assertUnsaid("example")
        }
    }

    @Test
    fun `after the number, trying again may find a yes, and stopping asks for a no`() {
        val finds = "If you said yes on the host meanwhile"
        assertSays(PairFailed.TryAgain, "The host cannot answer now", finds, afterNumber = true)
        for (how in Unreached.entries) {
            draw(Ending.NotPaired(unreached(how), afterNumber = true))
            assertSaid(finds)
        }
        assertSays(
            PairFailed.Stopped,
            "You stopped the pairing",
            "say no on the host, which may still ask",
            afterNumber = true,
        )
    }

    @Test
    fun `stopping at the number says what to do without pairing, by a new code and by the same`() {
        draw(Ending.NotPaired(PairFailed.Stopped, afterNumber = true))
        // A no uses the code up, so it is only for who does not want to pair.
        assertSaid("If you do not want to pair, say no on the host, which may still ask.")
        assertSaid(
            "If your host showed no number, this code was not its own: make a new one there.",
        )
        assertSaid("To pair after all, try the same code again, if its time is not over.")
    }

    @Test
    fun `what is no code of the app's says what to take instead`() {
        assertSays(
            Ending.BadCode.Newer,
            FIRST_SCAN,
            "The code is from a newer Swarmed",
            "Update this app",
        )
        assertSays(
            Ending.BadCode.ForBrowser,
            FIRST_SCAN,
            "This code is for a browser",
            "Press “Pair the phone app”",
        )
        assertSays(
            Ending.BadCode.NotOne,
            FIRST_SCAN,
            "This is no pairing code",
            "a part of it is missing",
        )
    }

    @Test
    fun `a clipboard without a text says what is wrong with it, and pastes first`() {
        assertSays(
            Ending.NothingPasted.Empty,
            FIRST_PASTE,
            "There is nothing to paste",
            "is empty",
        )
        assertSays(
            Ending.NothingPasted.NoText,
            FIRST_PASTE,
            "There is no text to paste",
            "such as a picture",
        )
    }

    @Test
    fun `a scanner that does not scan leaves pasting, which comes first where there is none`() {
        assertSays(
            Ending.NoScan.DidNotCome,
            FIRST_SCAN,
            "Google's scanner did not come",
            "paste the code's text",
        )
        assertSays(
            Ending.NoScan.NoPlayServices,
            FIRST_PASTE,
            "This phone has no scanner",
            "Paste the code's text",
        )
        assertSays(
            Ending.NoScan.NoCamera,
            FIRST_SCAN,
            "The scanner may not use the camera",
            "Allow the camera for Google Play services",
        )
        assertSays(
            Ending.NoScan.Failed(8),
            FIRST_SCAN,
            "Google's scanner broke off",
            "Its number for that is 8",
        )
    }

    private fun assertSays(
        why: PairFailed,
        heading: String,
        body: String,
        afterNumber: Boolean = false,
    ) {
        val ending = Ending.NotPaired(why, afterNumber)
        val first = if (ending.leavesTheCode) FIRST_SAME else FIRST_SCAN
        assertSays(ending, first, heading, body)
    }

    private fun assertSays(
        ending: Ending,
        buttons: List<String>,
        heading: String,
        vararg body: String,
    ) {
        draw(ending, sameCode = buttons == FIRST_SAME)
        compose.assertOn(heading)
        body.forEach(::assertSaid)
        assertEquals(heading, buttons, compose.buttons().map { it.text() })
    }

    private fun assertSaid(words: String) {
        compose.onNodeWithText(words, substring = true, ignoreCase = true).assertExists()
    }

    private fun assertUnsaid(words: String) {
        compose.onNodeWithText(words, substring = true, ignoreCase = true).assertDoesNotExist()
    }

    private fun draw(
        ending: Ending,
        sameCode: Boolean = true,
    ) {
        val again = suspend {}
        val step = Step.Over(ending, again.takeIf { sameCode })
        compose.draw { PairingScreen(step, compose.app.pairer, compose.app.list) }
    }

    private fun unreached(how: Unreached) = PairFailed.NotReached(how)

    private fun tooOld(
        side: Side,
        hostVersion: String = "0.9.1",
    ) = PairFailed.VersionsDoNotFit(side, hostVersion)

    private companion object {
        const val NEW = "make a new code"
        const val ONLINE_FIRST = "Check first that this phone is online"
        const val SAME = "the same code again"
        val FIRST_SAME = listOf("Try the same code", "Scan a code", "Paste a code")
        val FIRST_SCAN = listOf("Scan a code", "Paste a code")
        val FIRST_PASTE = listOf("Paste a code", "Scan a code")
    }
}
