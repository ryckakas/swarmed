package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The names that others chose, as a notice has them. */
class NoticeWordsTest {
    private fun words(
        title: String = "Water the roses",
        repository: String? = "garden",
        task: String = "water-the-roses",
        host: String = "Studio",
    ): NoticeWords {
        val wait = Wait(12, WaitingKind.NeedsYou, 100)
        return NoticeWords.of(Waiting(wait, title, repository, task, quiet = false), host)
    }

    private fun NoticeWords.all() = listOf(title, repository, task, host)

    /** The same text in every place that there is. */
    private fun everywhere(text: String) = words(text, text, text, text).all()

    @Test
    fun `names stay as they are, in any language and with any sign`() {
        val usual = listOf("Water the roses", "garden", "water-the-roses", "Studio")
        assertEquals(usual, words().all())
        for (title in listOf("fix: a.b (#12) + c/d", "\u85d4\u8587", "50 % <b>")) {
            assertEquals(title, words(title = title).title)
        }
    }

    @Test
    fun `each is one line`() {
        for (end in listOf("\n", "\r\n", "\t", "\u2028", "\u2029", "\u0085", " \n\n ")) {
            assertEquals(List(4) { "a b" }, everywhere("${end}a${end}b$end"))
        }
    }

    @Test
    fun `nothing turns the direction of the text beside it, or shows nothing`() {
        val turned = "a\u202eb\u2066c\u200fd\u200be\u00adf\u3164g"
        assertEquals(List(4) { "abcdefg" }, everywhere(turned))
    }

    @Test
    fun `an address stays text`() {
        val address = "https://example.com/a?b=c"
        assertEquals(address, words(title = address).title)
        assertEquals("call 0123 456789", words(task = "call 0123\n456789").task)
    }

    @Test
    fun `a very long one is cut between letters`() {
        val phone = "\ud83d\udcf1"
        val cut = everywhere(phone.repeat(100_000))
        assertEquals(listOf(60, 24, 60, 60).map(phone::repeat), cut)
        assertEquals("a".repeat(59), words(title = "a".repeat(59) + " b").title)
    }

    @Test
    fun `where nothing is left to show there is none, and never an empty text`() {
        for (nothing in listOf("", "  ", "\n", "\u200b", "\u202e\u3164")) {
            assertEquals(List(4) { null }, everywhere(nothing))
        }
        assertNull("a chat has none", words(repository = null).repository)
        assertEquals("water-the-roses", words(repository = null).task)
    }
}
