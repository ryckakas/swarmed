package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** Which versions of WebView a host's page is shown in, and what is wrong with the others. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class MisfitTest {
    private val lowest =
        RuntimeEnvironment.getApplication().resources.getInteger(R.integer.lowest_webview)

    private fun misfit(
        version: String?,
        hasAll: Boolean = true,
    ): Misfit? = misfitOf(version, lowest, hasAll)

    @Test
    fun `the lowest one fits, and every newer one`() {
        val versions =
            listOf("$lowest.0.0.0", "$lowest.0.7827.0", "$lowest.0.7827.0.1", "1000.0.7827.0")
        for (version in versions) assertNull(version, misfit(version))
    }

    @Test
    fun `an older one is said to be, with its number, whatever else it lacks`() {
        for (number in listOf(lowest - 1, 99, 0)) {
            for (hasAll in listOf(true, false)) {
                assertEquals(Misfit.Old(number), misfit("$number.9.9999.999", hasAll))
            }
        }
    }

    @Test
    fun `a maker's own count that looks like WebView's is taken for one`() =
        assertEquals(Misfit.Old(14), misfit("14.0.0.331"))

    @Test
    fun `without all that the app needs of it no version fits`() =
        assertEquals(Misfit.Lacks(1000), misfit("1000.0.7827.0", hasAll = false))

    @Test
    fun `a phone without a WebView has none`() =
        assertEquals(Misfit.None, misfit(null, hasAll = false))

    @Test
    fun `one that cannot be read is not taken for any`() {
        val versions =
            listOf(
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
        for (version in versions) {
            assertEquals(version.take(30), Misfit.Unreadable, misfit(version))
        }
    }
}
