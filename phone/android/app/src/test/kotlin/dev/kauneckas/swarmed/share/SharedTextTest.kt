package dev.kauneckas.swarmed.share

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What is left of a text that another app shares, by the table that the core is held to as well. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class SharedTextTest {
    private val table =
        generateSequence(File("").absoluteFile, File::getParentFile)
            .map { File(it, "crates/protocol/cases/shared-text.json") }
            .first(File::isFile)
            .let { JSONObject(it.readText()) }

    /** Characters as the table names them: one, or the first and the last of several. */
    private fun characters(name: String): Set<Int> =
        table.getJSONArray(name).let { all ->
            List(all.length(), all::getString).flatMapTo(mutableSetOf()) { written ->
                val ends = written.split('-').map { it.toInt(radix = 16) }
                ends.first()..ends.last()
            }
        }

    @Test
    fun `it is seen as the table for both sides says`() {
        val cases = table.getJSONArray("cases").let { List(it.length(), it::getJSONObject) }
        assertTrue(cases.isNotEmpty())
        for (case in cases) {
            val seen = plainText(case.getString("text"))
            assertEquals(case.getString("what"), case.getString("seen"), seen)
        }
        assertEquals(table.getInt("most"), LONGEST_TEXT)
    }

    @Test
    fun `of all characters that there are those are dropped that the table names`() {
        val lineEnds = characters("line_ends")
        val dropped = characters("dropped")
        val wrong =
            (0..Character.MAX_CODE_POINT).filter { character ->
                val itself = String(Character.toChars(character))
                val expected =
                    when {
                        character in lineEnds -> "a\nb"
                        character in dropped || character in HALVES -> "ab"
                        else -> "a${itself}b"
                    }
                plainText("a${itself}b") != expected
            }
        assertEquals(emptyList<String>(), wrong.map { "U+%04X".format(it) })
    }

    /** Rust has none, so the table cannot have them. */
    @Test
    fun `half of a character is dropped, and two halves in their order are one`() {
        val (first, second) = "\uD83C" to "\uDF39"
        assertEquals("ab", plainText("a${first}b$second"))
        assertEquals("ab", plainText("a$second${first}b"))
        assertEquals("a$first${second}b", plainText("a$first$first${second}b"))
    }

    @Test
    fun `one that is too long is refused and not cut, by what is left of it`() {
        val longest = "\uD83C\uDF39".repeat(LONGEST_TEXT)
        assertEquals(longest, plainText(longest))
        assertNull(plainText("${longest}a"))
        assertEquals(longest, plainText("$longest\u200B\u0000\uFEFF"))
        assertEquals("a\n".repeat(LONGEST_TEXT / 2), plainText("a\r\n".repeat(LONGEST_TEXT / 2)))
    }

    private companion object {
        val HALVES = Character.MIN_SURROGATE.code..Character.MAX_SURROGATE.code
    }
}
