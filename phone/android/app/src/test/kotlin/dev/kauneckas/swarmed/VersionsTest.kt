package dev.kauneckas.swarmed

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.lock.LockedPhone
import dev.kauneckas.swarmed.notices.ScriptedPushes
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.pairing.ScriptedRust
import dev.kauneckas.swarmed.rust.Loaded
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The versions of the app and of the Rust in it, while Rust loads and after. */
@RunWith(RobolectricTestRunner::class)
@Config(application = LoadsWhenTold::class)
class VersionsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `shows the version of Rust once it has loaded, and nothing moves`() {
        assertNothingMovesAs("Rust 1.2.3", Loaded.Ready(ScriptedRust()))
        compose.assertOn("Pair with a host")
    }

    @Test
    fun `says when Rust did not load, and stays open`() {
        assertNothingMovesAs("Rust did not load", Loaded.Failed(UnsatisfiedLinkError("a test")))
        compose.assertOn("The phone app cannot start")
        compose.onNodeWithText("Close the app and open it again.", substring = true).assertExists()
    }

    private fun assertNothingMovesAs(
        said: String,
        loaded: Loaded,
    ) {
        compose.assertOn("Opening")
        compose.onNodeWithText("Rust …").assertIsDisplayed()
        val before = places("Rust …")

        (compose.activity.application as LoadsWhenTold).told.complete(loaded)
        compose.waitUntil { compose.onAllNodes(hasText(said)).fetchSemanticsNodes().isNotEmpty() }

        compose.onNodeWithText(said).assertIsDisplayed()
        assertEquals(before, places(said))
    }

    private fun places(rust: String): List<Offset> =
        listOf(isHeading(), hasText("App ", substring = true), hasText(rust))
            .map { compose.onNode(it).fetchSemanticsNode().positionInRoot }
}

/** The app with a Rust side that loads when a test says so, and as what it says. */
class LoadsWhenTold(
    val told: CompletableDeferred<Loaded> = CompletableDeferred(),
) : SwarmedApp(
        load = { runBlocking { told.await() } },
        hosts = { _, _ -> ScriptedHosts() },
        locks = LockedPhone()::lock,
    ) {
    init {
        pushes = ScriptedPushes()
    }
}
