package dev.kauneckas.swarmed.page

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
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
            POLICY_NAME to POLICY,
        )

    @Test
    fun `a file is given with the host's headers, and its kind is named once`() {
        val file = file(sent + ("Content-Type" to "text/javascript; charset=utf-8"))
        val given = given(file)
        assertEquals("text/javascript", given.mimeType)
        assertEquals("utf-8", given.encoding)
        assertEquals(sent - POLICY_NAME, given.responseHeaders - POLICY_NAME - LIST_NAME)
        assertEquals(200, given.statusCode)
        assertTrue(given.reasonPhrase.isNotEmpty())
        assertArrayEquals(BODY, given.data.readBytes())
    }

    @Test
    fun `the header for the kind is found however it is written`() {
        val written = mapOf("content-type" to """text/css;Charset="UTF-8"""")
        val given = given(file(written))
        assertEquals("text/css", given.mimeType)
        assertEquals("UTF-8", given.encoding)
        assertEquals(setOf(POLICY_NAME, LIST_NAME), given.responseHeaders.keys)
    }

    @Test
    fun `a file without a kind is no script and no page, and one without a charset has none`() {
        assertEquals("application/octet-stream", given(file(emptyMap())).mimeType)
        val font = given(file(mapOf("Content-Type" to "font/woff2")))
        assertEquals("font/woff2", font.mimeType)
        assertNull(font.encoding)
    }

    @Test
    fun `every file has a policy of the app's beside the host's, whatever that says`() {
        val both = "$POLICY, connect-src 'self'"
        assertEquals(both, headersOf(sent)[POLICY_NAME])
        val small = headersOf(mapOf("content-security-policy" to POLICY))
        assertEquals(both, (small - LIST_NAME).values.single())
        assertEquals("connect-src 'self'", headersOf(emptyMap())[POLICY_NAME])
    }

    @Test
    fun `every file has the app's list of what it may connect to, and never one of the host's`() {
        assertEquals(LIST, headersOf(sent)[LIST_NAME])
        val hosts = mapOf("connection-allowlist" to """("https://a.example/*")""")
        assertEquals(mapOf(LIST_NAME to LIST), headersOf(hosts) - POLICY_NAME)
    }

    @Test
    fun `what is refused has nothing in it`() {
        val refused = refused()
        assertEquals(403, refused.statusCode)
        assertTrue(refused.reasonPhrase.isNotEmpty())
        assertEquals(0, refused.data.readBytes().size)
        val own = mapOf(POLICY_NAME to "connect-src 'self'", LIST_NAME to LIST)
        assertEquals("in a frame it is a document too", own, refused.responseHeaders)
    }

    private fun headersOf(sent: Map<String, String>) = given(file(sent)).responseHeaders

    private fun file(headers: Map<String, String>) = PageFile(200, headers, BODY.inputStream())

    private companion object {
        val BODY = "a body".toByteArray()
        const val POLICY_NAME = "Content-Security-Policy"
        const val LIST_NAME = "Connection-Allowlist"

        /** Word for word: a list that WebView cannot read has it show nothing. */
        const val LIST = """(response-origin "https://views.swarmed.invalid/*")"""
    }
}
