package dev.kauneckas.swarmed.page

import android.view.View
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** What the WebView is set to. What comes of it shows on a device alone. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageViewTest {
    private val web = WebView(RuntimeEnvironment.getApplication())

    @Test
    fun `the page runs, and keeps what the web lets it keep`() {
        web.shutIn()
        assertTrue(web.settings.javaScriptEnabled)
        assertTrue(web.settings.domStorageEnabled)
    }

    @Test
    fun `it reads no file, asks no network and has no cache`() {
        web.shutIn()
        val settings = web.settings
        assertFalse(settings.allowFileAccess)
        assertFalse(settings.allowContentAccess)
        assertTrue(settings.blockNetworkLoads)
        assertEquals(WebSettings.LOAD_NO_CACHE, settings.cacheMode)
        assertEquals(WebSettings.MIXED_CONTENT_NEVER_ALLOW, settings.mixedContentMode)
    }

    @Test
    fun `whoever an app asks hears what every Android phone says, and no more`() {
        val end = "AppleWebKit/537.36 (KHTML, like Gecko)"
        val model = "Linux; Android 17; A Phone 9 Build/CE4A.260930.018; wv"
        assertEquals(
            "Mozilla/5.0 (Linux; Android 10; K) $end Chrome/152.0.0.0 Mobile Safari/537.36",
            saysNoMoreThan(
                "Mozilla/5.0 ($model) $end Version/4.0 Chrome/152.0.7827.5 Mobile Safari/537.36",
            ),
        )
        web.settings.userAgentString = "Mozilla/5.0 ($model) $end Chrome/152.0.7827.5"
        web.shutIn()
        assertFalse("A Phone" in web.settings.userAgentString)
    }

    @Test
    fun `it opens no window and does not zoom`() {
        web.shutIn()
        val settings = web.settings
        assertFalse(settings.supportMultipleWindows())
        assertFalse(settings.javaScriptCanOpenWindowsAutomatically)
        assertFalse(settings.supportZoom())
        assertFalse(settings.builtInZoomControls)
        assertFalse(settings.displayZoomControls)
    }

    @Test
    fun `Android keeps nothing of it, and nobody fills it in`() {
        assertTrue(web.isSaveEnabled)
        web.shutIn()
        assertFalse(web.isSaveEnabled)
        val not = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        assertEquals(not, web.importantForAutofill)
    }

    @Test
    fun `the page is told of no keyboard and of no bar, for which there is room already`() {
        val heard = mutableListOf<WindowInsetsCompat>()
        val hears =
            object : WebView(RuntimeEnvironment.getApplication()) {
                override fun onApplyWindowInsets(insets: android.view.WindowInsets) =
                    super.onApplyWindowInsets(insets).also {
                        heard += WindowInsetsCompat.toWindowInsetsCompat(insets)
                    }
            }
        hears.hearsNoInsets()
        val all = listOf(Type.ime(), Type.systemBars(), Type.displayCutout())
        val takes = Insets.of(1, 2, 3, 4)
        val insets = WindowInsetsCompat.Builder()
        for (type in all) insets.setInsets(type, takes)
        ViewCompat.dispatchApplyWindowInsets(hears, insets.build())
        for (type in all) assertEquals(Insets.NONE, heard.single().getInsets(type))
    }
}
