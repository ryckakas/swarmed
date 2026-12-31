package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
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
        val both = "$POLICY, $PAGES_POLICY"
        assertEquals(both, headersOf(sent)[POLICY_NAME])
        val small = headersOf(mapOf("content-security-policy" to POLICY))
        assertEquals(both, (small - LIST_NAME).values.single())
        assertEquals(PAGES_POLICY, headersOf(emptyMap())[POLICY_NAME])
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
        val own = mapOf(POLICY_NAME to PAGES_POLICY, LIST_NAME to LIST)
        assertEquals("in a frame it is a document too", own, refused.responseHeaders)
    }

    @Test
    fun `a document has the host's policy with the app's own, and none of what the page has`() {
        val list = """("https://api.example.com:8443" "https://*.example.com")"""
        val answer = answer(mapOf(POLICY_NAME to HOSTS_POLICY, LIST_NAME to list))
        val given = given(Document(answer))
        assertEquals(200, given.statusCode)
        assertEquals("text/html", given.mimeType)
        assertEquals("utf-8", given.encoding)
        assertArrayEquals(BODY, given.data.readBytes())
        val expected =
            mapOf(
                POLICY_NAME to "$HOSTS_POLICY, $VIEWS_POLICY",
                LIST_NAME to list,
                "Cache-Control" to "no-store",
                "X-Content-Type-Options" to "nosniff",
                "Referrer-Policy" to "no-referrer",
            )
        assertEquals(expected, given.responseHeaders)
    }

    @Test
    fun `nothing else that the host sends with a document counts`() {
        val sent =
            mapOf(
                "content-security-policy" to HOSTS_POLICY,
                "connection-allowlist" to "()",
                "Content-Type" to "image/svg+xml",
                "Cache-Control" to "public, max-age=31536000",
                "Set-Cookie" to "a=b",
                "Service-Worker-Allowed" to "/",
                "Access-Control-Allow-Origin" to "*",
                "Refresh" to "0;url=https://a.example.com",
            )
        val given = given(Document(answer(sent)))
        val names = setOf(POLICY_NAME, LIST_NAME, "Cache-Control", "X-Content-Type-Options")
        assertEquals(names + "Referrer-Policy", given.responseHeaders.keys)
        assertEquals("$HOSTS_POLICY, $VIEWS_POLICY", given.responseHeaders[POLICY_NAME])
        assertEquals("no-store", given.responseHeaders["Cache-Control"])
        assertEquals("text/html", given.mimeType)
    }

    @Test
    fun `a document without a list, or with one that cannot be read, may connect to nothing`() {
        val lists =
            listOf(null, "", "(", "(response-origin)", """("https://127.0.0.1")""", "https://a.b")
        for (list in lists) {
            val sent = listOfNotNull(list?.let { LIST_NAME to it }).toMap()
            val headers = given(Document(answer(sent))).responseHeaders
            assertEquals(list, "()", headers[LIST_NAME])
            assertEquals(list, VIEWS_POLICY, headers[POLICY_NAME])
        }
    }

    @Test
    fun `what is refused in a frame's place is shut in as a document there`() {
        val refused = refused(isView = true)
        assertEquals(403, refused.statusCode)
        assertEquals(0, refused.data.readBytes().size)
        assertEquals("()", refused.responseHeaders[LIST_NAME])
        assertEquals(VIEWS_POLICY, refused.responseHeaders[POLICY_NAME])
    }

    private fun answer(headers: Map<String, String>) = Answer(200, headers, BODY)

    private fun headersOf(sent: Map<String, String>) = given(file(sent)).responseHeaders

    private fun file(headers: Map<String, String>) = PageFile(200, headers, BODY.inputStream())

    private companion object {
        val BODY = "a body".toByteArray()
        const val HOSTS_POLICY = "default-src 'none'; script-src 'unsafe-inline'"
        const val PAGES_POLICY = "connect-src 'self'; frame-src https://views.swarmed.invalid"
        const val VIEWS_POLICY =
            "sandbox allow-scripts; frame-ancestors https://app.swarmed.invalid"
        const val POLICY_NAME = "Content-Security-Policy"
        const val LIST_NAME = "Connection-Allowlist"

        /** Word for word: a list that WebView cannot read has it show nothing. */
        const val LIST = """(response-origin "https://views.swarmed.invalid/*")"""
    }
}
