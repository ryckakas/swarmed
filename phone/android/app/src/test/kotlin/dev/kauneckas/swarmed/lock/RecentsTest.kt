package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** By which of Android's two ways the recent apps show no picture, and that both are taken back. */
@RunWith(RobolectricTestRunner::class)
@Config(application = android.app.Application::class)
class RecentsTest {
    /** What Android is told, as nothing that it has says how that stands. */
    class Screen : Activity() {
        val shows = mutableListOf<Boolean>()

        override fun setRecentsScreenshotEnabled(enabled: Boolean) {
            shows += enabled
        }

        val isSecure get() = window.attributes.flags and FLAG_SECURE != 0
    }

    private fun screen() = Robolectric.buildActivity(Screen::class.java).create().get()

    @Test
    fun `from Android 13 on the picture alone is hidden, and screenshots go on`() {
        for (android in 33..36) {
            val screen = screen()
            for (isHidden in listOf(true, false, true)) {
                screen.hidesInRecents(isHidden, android)
                assertEquals("Android $android", !isHidden, screen.shows.last())
                assertEquals("Android $android", false, screen.isSecure)
            }
        }
    }

    @Test
    fun `before that the window is secure for as long as it is hidden`() {
        for (android in 29..32) {
            val screen = screen()
            for (isHidden in listOf(true, true, false, true)) {
                screen.hidesInRecents(isHidden, android)
                assertEquals("Android $android", isHidden, screen.isSecure)
            }
            assertEquals("Android $android", emptyList<Boolean>(), screen.shows)
        }
    }

    @Test
    fun `the row says that there are no screenshots on Android 10 to 12 alone`() {
        for (android in 29..36) {
            assertEquals("$android", android >= 33, hidesThePictureAlone(android))
        }
    }
}
