package dev.kauneckas.swarmed.hosts

import org.junit.Assert.assertEquals
import org.junit.Test

/** The same as Rust does to a name (`crates/protocol/src/shown.rs`), by the same examples. */
class HostNameTest {
    @Test
    fun `a name in any language stays as it is`() {
        for (name in listOf("Studio", "Zo\u00eb\u2019s Mac", "\u624b\u673a", "\ud83d\udcf1 one")) {
            assertEquals(name, shownName(name))
        }
    }

    @Test
    fun `a name is one line of what can be seen`() {
        assertEquals("a b c", shownName("  a\r\n\tb\u2028c  "))
        assertEquals("[2Jab", shownName("\u001b[2Ja\u0007\u009bb"))
        assertEquals("abc", shownName("a\u202eb\u200bc\udb40\udc41"))
        assertEquals("Studio", shownName("St\u200bu\u202ed\u2066io\ufeff"))
    }

    @Test
    fun `a name holds nothing that shows nothing`() {
        val unseen =
            "\u00ad\u034f\u061c\u115f\u1160\u17b4\u180b\u180e\u2060\u2800\u3164\ufe00\ufe0f" +
                "\uffa0\ufff9\ud82f\udca0\ud834\udd73\udb40\udd00\ue000\ud800"
        assertEquals("Studio", shownName("Stu${unseen}dio$unseen"))
        for (nothing in listOf("", " \n ", "\u200b\n", "\u200b\u3164 \u2800", "\u202e")) {
            assertEquals("", shownName(nothing))
        }
    }

    @Test
    fun `a long name is cut between letters and without a space at its end`() {
        val phone = "\ud83d\udcf1"
        assertEquals(phone.repeat(HOST_NAME_LENGTH), shownName(phone.repeat(500)))
        val letters = "a".repeat(HOST_NAME_LENGTH - 1)
        assertEquals(letters, shownName("$letters b"))
    }
}
