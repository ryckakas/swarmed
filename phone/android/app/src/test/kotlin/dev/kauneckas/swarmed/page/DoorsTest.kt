package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** Where a page's requests lead, whatever a hostile page writes. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class DoorsTest : StartsUi() {
    /** Which file the door for [address] leads to, or null if it leads to none. */
    private fun pathOf(
        address: String,
        method: String = "GET",
    ): String? = (doorFor(address, method) as? Door.File)?.path

    /** The same for what a frame shows. */
    private fun viewOf(
        address: String,
        method: String = "GET",
    ): String? = (doorFor(address, method) as? Door.View)?.path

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

    /** Each way to write [origin], or something close to it, that is not its address. */
    private fun almost(origin: String): List<String> {
        val name = origin.removePrefix("https://")
        return listOf(
            origin,
            "$origin?a",
            "$origin#a",
            " $origin/",
            "\n$origin/",
            "$origin\\a.js",
            "$origin\t/a.js",
            "$origin:443/",
            "$origin:8443/",
            "$origin:/",
            "$origin./",
            "$origin.example.com/",
            "$origin%2Fa.js",
            "$origin%00/",
            "$origin@example.com/",
            "https://$name@example.com/a.js",
            "https://user@$name/",
            "https://user:word@$name/",
            "https://@$name/",
            "https://${name.replaceFirstChar(Char::uppercase)}/",
            "HTTPS://$name/",
            "https://${name.replace('a', '\u0430')}/",
            "https://%${name.first().code.toString(radix = 16)}${name.drop(1)}/",
            "https:/$name/",
            "https:$name/",
            """https:\\$name\""",
            "https:///$name/",
            "http://$name/",
            "ws://$name/",
            "wss://$name/",
            "ftp://$name/",
            "blob:$origin/0b5c2b1e",
            "filesystem:$origin/temporary/a",
            "view-source:$origin/",
            "https://other.$name/",
            "https://${name.replaceFirst(".", "")}/",
        )
    }

    @Test
    fun `every other address leads out of the phone, and to nothing of the app's`() {
        val addresses =
            almost(PAGE_ADDRESS) + almost(VIEWS_ADDRESS) +
                listOf(
                    "",
                    "/",
                    "/assets/a.js",
                    "https://swarmed.invalid/",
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
        for (address in addresses) assertEquals(address, Door.Out, doorFor(address, "GET"))
    }

    @Test
    fun `the views' address leads to the document that its path names, and to no file`() {
        val id = "/11221122112211221122112211221122"
        val paths = mapOf(id to id, "$id?a=/b" to id, "$id#a" to id, "/" to "/", "/a/b" to "/a/b")
        for ((written, path) in paths) {
            assertEquals(written, path, viewOf(VIEWS_ADDRESS + written))
            assertNull(written, pathOf(VIEWS_ADDRESS + written))
            assertNull(written, viewOf(PAGE_ADDRESS + written))
        }
    }

    @Test
    fun `a shared image is at the page's address alone, by all that follows`() {
        val word = "k3v9x0q7w2m5t8b1n4c6d0f2g"

        fun wordOf(address: String) = (doorFor(address, "GET") as? Door.Shared)?.word
        val words =
            mapOf(
                "/share/$word" to word,
                "/share/$word?a=/b#c" to word,
                "/share/" to "",
                "/share/$word/" to "$word/",
                "/share/a/../b" to "a/../b",
            )
        for ((written, named) in words) {
            assertEquals(written, named, wordOf(PAGE_ADDRESS + written))
            assertNull(written, wordOf(VIEWS_ADDRESS + written))
            assertNull(written, wordOf("https://example.com$written"))
            assertEquals(written, true, doorFor(PAGE_ADDRESS + written, "POST") is Door.Shut)
        }
        for (other in listOf("/share", "/Share/$word", "//share/$word", "/a/share/$word")) {
            assertNull(other, wordOf(PAGE_ADDRESS + other))
        }
    }

    @Test
    fun `nothing but GET leads to a file or a document, and none of it out of the phone`() {
        val methods =
            listOf("POST", "HEAD", "PUT", "DELETE", "OPTIONS", "PATCH", "TRACE", "get", "GET ", "")
        for (method in methods) {
            assertEquals(method, false, (doorFor("$PAGE_ADDRESS/", method) as Door.Shut).isViews)
            assertEquals(method, true, (doorFor("$VIEWS_ADDRESS/a", method) as Door.Shut).isViews)
        }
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
                    "/etc/hosts",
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
