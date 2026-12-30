package dev.kauneckas.swarmed.page

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What the app opens for an MCP app, by the list that a host sends with it. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ReachTest {
    /** The table that the host is held to as well. */
    private val table =
        generateSequence(File("").absoluteFile, File::getParentFile)
            .map { File(it, "crates/protocol/cases/origins.json") }
            .first(File::isFile)
            .let { JSONObject(it.readText()) }

    private val cases =
        table.getJSONArray("origins").let { all ->
            List(all.length()) { at ->
                all.getJSONObject(at).run { getString("origin") to getBoolean("opens") }
            }
        }

    @Test
    fun `it opens the origins that the host may send, and no other that a list could name`() {
        assertTrue(cases.any { (_, opens) -> opens } && cases.any { (_, opens) -> !opens })
        for ((origin, opens) in cases) {
            val opened = reachesOf("""("$origin")""")
            // The one with quotes in it is no origin, but in a list it is two good ones.
            val expected =
                if (origin == TWO) {
                    2
                } else if (opens) {
                    1
                } else {
                    0
                }
            assertEquals(origin, expected, opened.size)
        }
    }

    @Test
    fun `one that is refused leaves none of the others`() {
        for ((origin, _) in cases.filter { (origin, opens) -> !opens && origin != TWO }) {
            val list = """("https://good.example.com" "$origin")"""
            assertEquals(origin, emptySet<Reach>(), reachesOf(list))
        }
    }

    @Test
    fun `it reads the lists that hosts write, and writes them the same`() {
        val lists =
            listOf(
                "()",
                """("https://api.example.com")""",
                """("https://a.example.com:8443" "https://*.b.example.com" "https://c.example.com")""",
            )
        for (list in lists) assertEquals(list, listOfReaches(reachesOf(list)))
        assertEquals(
            setOf(Reach("a.example.com", 8443), Reach("*.b.example.com", 443)),
            reachesOf("""("https://a.example.com:8443" "https://*.b.example.com")"""),
        )
        // The usual port is one origin, however it is written.
        val both = """("https://a.example.com" "https://a.example.com:443")"""
        assertEquals("""("https://a.example.com")""", listOfReaches(reachesOf(both)))
    }

    @Test
    fun `a list in any other form opens nothing`() {
        val one = "\"https://a.example.com\""
        val lists =
            listOf(
                null,
                "",
                "(",
                ")",
                "( )",
                "(())",
                one,
                "($one",
                "$one)",
                " ($one)",
                "($one) ",
                "( $one)",
                "($one )",
                "($one  $one)",
                "($one,$one)",
                "($one$one)",
                "($one), ($one)",
                "($one);report-to=x",
                "($one;x)",
                "(https://a.example.com)",
                "('https://a.example.com')",
                "(\"https://a.example.com)",
                "(\")",
                "(\"\")",
                "(response-origin)",
                "(response-origin $one)",
                "($one response-origin)",
                "(\"https://a.example.com/*\")",
                "($one\t$one)",
                "($one\n)",
            )
        for (list in lists) assertEquals(list, emptySet<Reach>(), reachesOf(list))
    }

    @Test
    fun `it opens as many as an app may have, and past that none`() {
        val most = table.getInt("most")
        val name = List(3) { "a".repeat(63) }.joinToString(".")

        // Each as long as one can be.
        fun list(size: Int) =
            List(size) { "\"https://${"$it".padStart(61 - 5, 'a')}.$name:65535\"" }
                .joinToString(" ", "(", ")")
        assertEquals(most, reachesOf(list(most)).size)
        assertEquals(0, reachesOf(list(most + 1)).size)
    }

    @Test
    fun `an address is of the origin that is open, letter by letter`() {
        val one = Reach("api.example.com", 443)
        assertHas(
            one,
            "https://api.example.com/",
            "https://api.example.com/a?b=https://other.example/#c",
            "https://api.example.com?a",
            "https://api.example.com",
            "https://api.example.com:443/",
        )
        assertHasNot(
            one,
            "https://api.example.com:8443/",
            "https://api.example.com:4430/",
            "https://api.example.com:/",
            "https://api.example.com./",
            "https://api.example.com.other.example/",
            "https://notapi.example.com/",
            "https://a.api.example.com/",
            "https://example.com/",
            "https://user@api.example.com/",
            "https://api.example.com@other.example/",
            "https://other.example/https://api.example.com/",
            "https://other.example?api.example.com",
            "https://other.example#api.example.com",
            "https://API.example.com/",
            "http://api.example.com/",
            "wss://api.example.com/",
            "ftp://api.example.com/",
            "blob:https://api.example.com/a",
            " https://api.example.com/",
            "https:/api.example.com/",
            "//api.example.com/",
            "",
        )
        val port = Reach("api.example.com", 8443)
        assertHas(port, "https://api.example.com:8443/a")
        assertHasNot(
            port,
            "https://api.example.com/",
            "https://api.example.com:443/",
            "https://api.example.com:18443/",
            "https://api.example.com:8443:8443/",
            "https://api.example.com:8443@other.example/",
        )
    }

    @Test
    fun `all names below one are open, and not that one itself`() {
        val below = Reach("*.example.com", 443)
        assertHas(below, "https://a.example.com/", "https://a.b.example.com/")
        assertHasNot(
            below,
            "https://example.com/",
            "https://.example.com/",
            "https://notexample.com/",
            "https://a.example.com:8443/",
            "https://a.example.com.other.example/",
            "https://user@a.example.com/",
            "https://other.example\\.example.com/",
            "https://*.example.com/",
            "https://a:1.example.com/",
        )
    }

    @Test
    fun `a rule of the proxy's names the port, and no scheme`() {
        assertEquals("api.example.com:443", Reach("api.example.com", 443).rule)
        assertEquals("*.example.com:8443", Reach("*.example.com", 8443).rule)
    }

    private fun assertHas(
        reach: Reach,
        vararg addresses: String,
    ) = addresses.forEach { assertTrue(it, reach.has(it)) }

    private fun assertHasNot(
        reach: Reach,
        vararg addresses: String,
    ) = addresses.forEach { assertFalse(it, reach.has(it)) }

    private companion object {
        const val TWO = "https://a.example.com\" \"https://b.example.com"
    }
}
