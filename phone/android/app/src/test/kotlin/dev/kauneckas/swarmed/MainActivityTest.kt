package dev.kauneckas.swarmed

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
class MainActivityTest {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    @Test
    @Config(qualifiers = "notnight")
    fun `opens on the screen without a host, in light`() {
        assertSaysThatNoHostIsPaired()
        assertEquals(Color(0xfff1e8ee), background())
    }

    @Test
    @Config(qualifiers = "night")
    fun `opens on the screen without a host, in dark`() {
        assertSaysThatNoHostIsPaired()
        assertEquals(Color(0xff1a1420), background())
    }

    private fun assertSaysThatNoHostIsPaired() {
        compose.onNodeWithText("No host is paired").assertIsDisplayed().assert(isHeading())
        compose
            .onNodeWithText("This build of the phone app cannot pair with a host yet.")
            .assertIsDisplayed()
    }

    private fun background(): Color = compose.onRoot().captureToImage().toPixelMap()[0, 0]
}
