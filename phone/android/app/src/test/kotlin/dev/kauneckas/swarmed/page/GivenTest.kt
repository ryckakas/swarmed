package dev.kauneckas.swarmed.page

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a page gets when it asks for one of its files, and what it gets when it does not. */
@RunWith(RobolectricTestRunner::class)
@Config(application = android.app.Application::class)
class GivenTest {
    private val sent =
        mapOf(
            "Cache-Control" to "no-cache",
            "X-Content-Type-Options" to "nosniff",
            "Content-Security-Policy" to POLICY,
        )

    @Test
    fun `a file is given with the host's headers, and its kind is named once`() {
        val file = file(sent + ("Content-Type" to "text/javascript; charset=utf-8"))
        val given = given(file, isRoot = false)
        assertEquals("text/javascript", given.mimeType)
        assertEquals("utf-8", given.encoding)
        assertEquals(sent, given.responseHeaders)
        assertEquals(200, given.statusCode)
        assertTrue(given.reasonPhrase.isNotEmpty())
        assertArrayEquals(BODY, given.data.readBytes())
    }

    @Test
    fun `the header for the kind is found however it is written`() {
        val written = mapOf("content-type" to """text/css;Charset="UTF-8"""")
        val given = given(file(written), isRoot = false)
        assertEquals("text/css", given.mimeType)
        assertEquals("UTF-8", given.encoding)
        assertEquals(emptyMap<String, String>(), given.responseHeaders)
    }

    @Test
    fun `a file without a kind is no script and no page, and one without a charset has none`() {
        assertEquals("application/octet-stream", given(file(emptyMap()), false).mimeType)
        val font = given(file(mapOf("Content-Type" to "font/woff2")), false)
        assertEquals("font/woff2", font.mimeType)
        assertNull(font.encoding)
    }

    @Test
    fun `the page itself has a policy of the app's beside the host's, whatever that says`() {
        val name = "Content-Security-Policy"
        val both = "$POLICY, connect-src 'self'"
        assertEquals(both, ofRoot(sent)[name])
        assertEquals(sent - name, ofRoot(sent) - name - LIST)
        val small = ofRoot(mapOf("content-security-policy" to POLICY))
        assertEquals(both, (small - LIST).values.single())
        assertEquals(mapOf(name to "connect-src 'self'"), ofRoot(emptyMap()) - LIST)
    }

    @Test
    fun `the page itself has the app's list of what it may connect to, and no file has one`() {
        // Word for word: a list that WebView cannot read has it show nothing.
        val list = """(response-origin "https://views.swarmed.invalid/*")"""
        assertEquals(list, ofRoot(sent)[LIST])
        val hosts = mapOf("connection-allowlist" to """("https://a.example/*")""")
        assertEquals(mapOf(LIST to list), ofRoot(hosts) - "Content-Security-Policy")
        assertFalse(LIST in given(file(sent), isRoot = false).responseHeaders)
    }

    @Test
    fun `what is refused has nothing in it`() {
        val refused = refused()
        assertEquals(403, refused.statusCode)
        assertTrue(refused.reasonPhrase.isNotEmpty())
        assertEquals(0, refused.data.readBytes().size)
    }

    private fun ofRoot(headers: Map<String, String>) =
        given(file(headers), isRoot = true).responseHeaders

    private fun file(headers: Map<String, String>) = PageFile(200, headers, BODY.inputStream())

    private companion object {
        val BODY = "a body".toByteArray()
        const val LIST = "Connection-Allowlist"
    }
}
