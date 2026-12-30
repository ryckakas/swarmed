package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** By which of Android's two ways nobody else gets what is on the screen, and that both are taken back. */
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

    /** Open and closed, with a picture and without, in an order that takes back each by itself. */
    private val all =
        listOf(
            true to true,
            false to true,
            true to true,
            true to false,
            false to false,
            true to false,
        )

    @Test
    fun `from Android 13 on the picture alone is hidden, and only a closed window is secure`() {
        for (android in 33..36) {
            val screen = screen()
            for ((isClosed, hidesPicture) in all) {
                screen.keepsToItself(isClosed, hidesPicture, isOnTop = true, android)
                assertEquals("Android $android", !hidesPicture, screen.shows.last())
                assertEquals("Android $android", isClosed, screen.isSecure)
            }
        }
    }

    /** What is hidden is this one's own picture, and not that of what lies over it. */
    @Test
    fun `there it is secure as well under something else, if the picture is to be hidden`() {
        for (android in 33..36) {
            val screen = screen()
            for ((isClosed, hidesPicture) in all) {
                screen.keepsToItself(isClosed, hidesPicture, isOnTop = false, android)
                assertEquals("Android $android", isClosed || hidesPicture, screen.isSecure)
                screen.keepsToItself(isClosed, hidesPicture, isOnTop = true, android)
                assertEquals("Android $android", isClosed, screen.isSecure)
            }
        }
    }

    @Test
    fun `before that the window is secure for both, and neither takes it from the other`() {
        for (android in 29..32) {
            val screen = screen()
            for ((isClosed, hidesPicture) in all) {
                for (isOnTop in listOf(true, false)) {
                    screen.keepsToItself(isClosed, hidesPicture, isOnTop, android)
                    assertEquals("Android $android", isClosed || hidesPicture, screen.isSecure)
                }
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
