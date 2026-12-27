package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** That a page's requests lead to its own files or nowhere, whatever a hostile page writes. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class DoorsTest : StartsUi() {
    /** What the door for [address] leads to, or null if it is shut. */
    private fun pathOf(
        address: String,
        method: String = "GET",
    ): String? = (doorFor(address, method) as? Door.File)?.path

    @Test
    fun `the page's address leads to the file that its path names`() {
        val paths =
            mapOf(
                "/" to "/",
                "/assets/index-Bc1_x.js" to "/assets/index-Bc1_x.js",
                "/assets/a.js?v=2" to "/assets/a.js",
                "/?a=https://example.com/b" to "/",
                "/#a?b" to "/",
                "/a.js#b" to "/a.js",
            )
        for ((written, path) in paths) assertEquals(written, path, pathOf(PAGE_ADDRESS + written))
    }

    @Test
    fun `every other address is shut`() {
        val addresses =
            listOf(
                "",
                "/",
                "/assets/a.js",
                PAGE_ADDRESS,
                "$PAGE_ADDRESS?a",
                "$PAGE_ADDRESS#a",
                " $PAGE_ADDRESS/",
                "\n$PAGE_ADDRESS/",
                "$PAGE_ADDRESS\\a.js",
                "$PAGE_ADDRESS\t/a.js",
                "$PAGE_ADDRESS:443/",
                "$PAGE_ADDRESS:8443/",
                "$PAGE_ADDRESS:/",
                "$PAGE_ADDRESS./",
                "$PAGE_ADDRESS.example.com/",
                "$PAGE_ADDRESS%2Fa.js",
                "$PAGE_ADDRESS%00/",
                "$PAGE_ADDRESS@example.com/",
                "https://app.swarmed.invalid@example.com/a.js",
                "https://user@app.swarmed.invalid/",
                "https://user:word@app.swarmed.invalid/",
                "https://@app.swarmed.invalid/",
                "https://APP.swarmed.invalid/",
                "HTTPS://app.swarmed.invalid/",
                "https://\u0430pp.swarmed.invalid/",
                "https://%61pp.swarmed.invalid/",
                "https:/app.swarmed.invalid/",
                "https:app.swarmed.invalid/",
                """https:\\app.swarmed.invalid\""",
                "https:///app.swarmed.invalid/",
                "http://app.swarmed.invalid/",
                "ws://app.swarmed.invalid/",
                "wss://app.swarmed.invalid/",
                "ftp://app.swarmed.invalid/",
                "blob:$PAGE_ADDRESS/0b5c2b1e",
                "filesystem:$PAGE_ADDRESS/temporary/a",
                "view-source:$PAGE_ADDRESS/",
                "https://swarmed.invalid/",
                "https://other.app.swarmed.invalid/",
                "https://appswarmed.invalid/",
                "https://example.com/?$PAGE_ADDRESS/",
                "https://example.com/#$PAGE_ADDRESS/",
                "https://example.com/$PAGE_ADDRESS/",
                "https://127.0.0.1/",
                "file:///etc/hosts",
                "content://settings/system",
                "data:text/html,a",
                "about:blank",
                "about:srcdoc",
                "javascript:1",
            )
        for (address in addresses) assertNull(address, pathOf(address))
    }

    @Test
    fun `the views' address is shut, as long as the app shows none`() {
        assertNull(pathOf("$VIEWS_ADDRESS/"))
        assertNull(pathOf("$VIEWS_ADDRESS/view/1"))
    }

    @Test
    fun `nothing but GET leads to a file`() {
        val methods =
            listOf("POST", "HEAD", "PUT", "DELETE", "OPTIONS", "PATCH", "TRACE", "get", "GET ", "")
        for (method in methods) assertNull(method, pathOf("$PAGE_ADDRESS/", method))
    }

    /** The door hands on what is written, and the list of files is what decides. */
    @Test
    fun `a path that is not written as the list has it names no file`() =
        started { app ->
            val host = ScriptedUiHost(one)
            app.follows(host)
            host.comes()
            passes()
            val page = app.opens()
            assertEquals("main.js of one", "assets/main.js of one", page.at("/assets/main.js"))
            val paths =
                listOf(
                    "//",
                    "//assets/main.js",
                    "/assets//main.js",
                    "/assets/main.js/",
                    "/assets/./main.js",
                    "/assets/../assets/main.js",
                    "/../assets/main.js",
                    "/..",
                    "/%2e%2e/assets/main.js",
                    "/assets%2Fmain.js",
                    "/assets%2fmain.js",
                    "/assets%5Cmain.js",
                    "/assets\\main.js",
                    "/assets/main%2Ejs",
                    "/assets/main.js%00",
                    "/assets/main.js\u0000",
                    "/assets/main.js%3Fa",
                    "/assets/main.js;a",
                    "/assets/MAIN.js",
                    "/ assets/main.js",
                    "/assets",
                    "/assets/",
                    "/$LIST_FILE",
                    "/$FINGERPRINT_FILE",
                    "/data/data/dev.kauneckas.swarmed/files",
                )
            for (path in paths) assertNull(path, page.at(path))
        }

    private fun OpenPage.at(path: String): String? = pathOf(PAGE_ADDRESS + path)?.let(::text)

    @Test
    fun `both addresses are the ones that the host knows`() {
        val named = Regex("""pub const (\w+): &str = "([^"]*)";""")
        val source =
            generateSequence(File("").absoluteFile, File::getParentFile)
                .map { File(it, "crates/protocol/src/address.rs") }
                .first(File::isFile)
                .readText()
        assertEquals(
            mapOf("PAGE_ADDRESS" to PAGE_ADDRESS, "VIEWS_ADDRESS" to VIEWS_ADDRESS),
            named.findAll(source).associate { it.groupValues[1] to it.groupValues[2] },
        )
    }
}
