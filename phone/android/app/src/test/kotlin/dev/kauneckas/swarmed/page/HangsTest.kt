package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** When a renderer that hangs is ended. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class HangsTest {
    private val view = WebView(ApplicationProvider.getApplicationContext())
    private var hasDocuments = true
    private var ended = 0
    private val hangs = Hangs({ hasDocuments }) { ended++ }

    private fun hangs() = hangs.onRenderProcessUnresponsive(view, null)

    private fun answers() = hangs.onRenderProcessResponsive(view, null)

    @Test
    fun `it is ended at the second time in a row, and an answer has it begin anew`() {
        repeat(3) {
            hangs()
            answers()
        }
        assertEquals(0, ended)
        hangs()
        assertEquals(0, ended)
        hangs()
        assertEquals(1, ended)
    }

    @Test
    fun `a page that has nothing of anybody else's is left as it is`() {
        hasDocuments = false
        repeat(10) { hangs() }
        assertEquals(0, ended)
    }
}
