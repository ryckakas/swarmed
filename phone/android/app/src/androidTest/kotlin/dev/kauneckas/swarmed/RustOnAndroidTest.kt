package dev.kauneckas.swarmed

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.rust.Loaded
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The app with its Rust library on a real Android. phone/device-test.sh runs these, on one device.
 *
 * It counts a test that was left out as a failed one: each runs on every Android the app does.
 */
@RunWith(AndroidJUnit4::class)
class RustOnAndroidTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    fun the_screen_shows_the_version_that_rust_says() {
        val version = Regex("""Rust \d+\.\d+\.\d+""")
        compose.waitUntil(WAIT) {
            val shown = compose.onAllNodes(hasText("Rust ", substring = true)).fetchSemanticsNodes()
            shown.isNotEmpty() && loaded() != null
        }
        val ready = loaded() as Loaded.Ready
        val said = "Rust ${ready.rust.version}"
        assertTrue(said, said.matches(version))
        compose.onNodeWithText(said).assertIsDisplayed()
    }

    private fun loaded(): Loaded? = (compose.activity.application as SwarmedApp).rust.value

    private companion object {
        /** For an emulator that has just started, which is slow. */
        const val WAIT = 30_000L
    }
}
