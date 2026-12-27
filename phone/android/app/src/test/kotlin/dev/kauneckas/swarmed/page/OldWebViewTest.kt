package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.R
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** Which versions of WebView a host's page is shown in. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class OldWebViewTest {
    private val lowest =
        RuntimeEnvironment.getApplication().resources.getInteger(R.integer.lowest_webview)

    private fun fits(
        version: String?,
        hasListener: Boolean = true,
    ): Boolean = webViewFits(version, lowest, hasListener)

    @Test
    fun `the lowest one fits, and every newer one`() {
        val versions =
            listOf("$lowest.0.0.0", "$lowest.0.7827.0", "$lowest.0.7827.0.1", "1000.0.7827.0")
        for (version in versions) assertTrue(version, fits(version))
    }

    @Test
    fun `an older one does not fit`() {
        for (version in listOf("${lowest - 1}.9.9999.999", "99.0.4844.88", "0.0.0.0")) {
            assertFalse(version, fits(version))
        }
    }

    @Test
    fun `without all that the app needs of it no version fits`() =
        assertFalse(fits("1000.0.7827.0", hasListener = false))

    @Test
    fun `one that cannot be read does not fit`() {
        val versions =
            listOf(
                null,
                "",
                " ",
                "1000",
                "1000.",
                "1000.0",
                "1000.0.7827",
                "1000.0.7827.0.1.2",
                "1000.0.7827.0-beta",
                "1000.0.7827.0\n",
                " 1000.0.7827.0",
                "+1000.0.7827.0",
                "-1000.0.7827.0",
                "v1000.0.7827.0",
                "WebView 1000.0.7827.0",
                "1000,0,7827,0",
                "0x1000.0.7827.0",
                "\u0661\u0660\u0660\u0660.0.7827.0",
                "9999999999.0.7827.0",
                "9".repeat(100_000),
            )
        for (version in versions) assertFalse(version?.take(30), fits(version))
    }
}
