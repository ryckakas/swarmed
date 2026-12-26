package dev.kauneckas.swarmed

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The two lines with the versions, while Rust loads and after. */
@RunWith(RobolectricTestRunner::class)
@Config(application = LoadsWhenTold::class)
class VersionsTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun `shows the version of Rust once it has loaded, and nothing moves`() {
        assertNothingMovesAs("Rust 1.2.3", Loaded.Ready(OnlyAVersion("1.2.3")))
    }

    @Test
    fun `says when Rust did not load, and stays open`() {
        assertNothingMovesAs("Rust did not load", Loaded.Failed(UnsatisfiedLinkError("a test")))
        compose.onNodeWithText("No host is paired").assertIsDisplayed()
    }

    private fun assertNothingMovesAs(
        said: String,
        loaded: Loaded,
    ) {
        compose.onNodeWithText("Rust …").assertIsDisplayed()
        val before = placesOfTheRest()
        val waiting = place("Rust …")

        (compose.activity.application as LoadsWhenTold).told.complete(loaded)
        compose.waitUntil { compose.onAllNodes(hasText(said)).fetchSemanticsNodes().isNotEmpty() }

        compose.onNodeWithText(said).assertIsDisplayed()
        assertEquals(before, placesOfTheRest())
        assertEquals(waiting, place(said))
    }

    private fun placesOfTheRest(): List<Rect> =
        listOf("No host is paired", "App ").map { place(it) }

    private fun place(text: String): Rect =
        compose.onNodeWithText(text, substring = true).fetchSemanticsNode().boundsInRoot
}

/** The app with a Rust side that loads when a test says so, and as what it says. */
class LoadsWhenTold(
    val told: CompletableDeferred<Loaded> = CompletableDeferred(),
) : SwarmedApp({ runBlocking { told.await() } })

private class OnlyAVersion(
    override val version: String,
) : Rust {
    override fun newKey(): KeyRead = error(NOT_HERE)

    override fun key(bytes: ByteArray): KeyRead = error(NOT_HERE)

    override fun code(text: String): CodeRead = error(NOT_HERE)

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead = error(NOT_HERE)

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = error(NOT_HERE)

    private companion object {
        const val NOT_HERE = "the screen needs only the version"
    }
}
