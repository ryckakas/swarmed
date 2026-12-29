package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.Character.UnicodeScript

/** What a page may have the app's own screens say in its words. */
class PlainLinesTest {
    private fun signs(vararg each: Int): String = each.joinToString("") { Character.toString(it) }

    private fun assertLeftOut(entry: String) =
        assertEquals(entry, listOf("before", "after"), plainLines("before\n$entry\nafter"))

    private fun assertStays(entry: String) = assertEquals(listOf(entry), plainLines(entry))

    @Test
    fun `what a host is to say of its screens today passes as it is`() {
        val all = listOf("Agents' views and MCP apps", "Photos in a message")
        assertEquals(all, plainLines(all.joinToString("\n")))
        assertStays("Files, up to 20 MB (not videos) & more")
        assertStays("The host\u2019s own colours, in all 3 lists - at last")
    }

    @Test
    fun `an address is left out whole, however it is spelled`() {
        val addresses =
            listOf(
                "https://get.example",
                "HTTPS://GET.EXAMPLE/app",
                "get.example",
                "Get it at get.example today",
                "get . example",
                "get\u200b.\u200bexample",
                "mailto:me@get.example",
                "me@get",
                "//get",
                """\\get\app""",
                "10.0.0.1",
                "[::1]",
                "intent:get",
                "get%2Eexample",
                "xn--get-example_1",
                "get?app=1#new",
            )
        addresses.forEach(::assertLeftOut)
    }

    @Test
    fun `so is one with signs that only look like those of an address`() {
        // One dot leader, ideographic and full-width stops, a middle dot, a bullet, and an ellipsis.
        val dots = listOf(0x2024, 0x3002, 0xff0e, 0xff61, 0xb7, 0x30fb, 0x2022, 0x2026, 0x0701)
        // Letters, digits and marks: of Lisu, Latin, Korean, Arabic, Coptic, Canada, music and more.
        val letters =
            listOf(0xa4f8, 0xa4fa, 0xa4fb, 0xa4fd, 0xa78f, 0x140, 0x318d, 0x119e, 0x660, 0x6f0) +
                listOf(0x1d16d, 0x302d, 0x302e, 0xabec, 0x1427, 0x2d0, 0x2d1, 0x903, 0x1038) +
                listOf(0x1c0, 0x1c3, 0x2cc7, 0x3033, 0x4e36, 0x4e3f)
        // The slashes of a fraction and of a division, a wide one, and wide and other colons.
        val others = listOf(0x2044, 0x2215, 0xff0f, 0xff1a, 0x2236, 0xa789, 0x5c3, 0xfe55)
        for (sign in dots + letters + others) {
            assertLeftOut("get${signs(sign)}example")
            assertLeftOut("Get it at get${signs(sign)}example")
        }
        // GOOGLE.COM in Lisu, and an address of numbers with the zero of Arabic for a dot.
        assertLeftOut(signs(0xa4d6, 0xa4f3, 0xa4f3, 0xa4d6, 0xa4e1, 0xa4f0, 0xa4f8, 0xa4da, 0xa4f3))
        assertLeftOut("10\u06600\u06600\u06601")
        assertLeftOut("\u0645\u062b\u0627\u0644\u0660\u0643\u0648\u0645")
        // The other digits of Arabic, beside letters and digits of another script.
        assertLeftOut("example\u0661\u0660com")
        assertLeftOut("example\u06f1\u06f0com")
        assertLeftOut("\u0661\u0660com")
        assertLeftOut("Get 1\u0661\u06601\u0661\u06601")
        // Marks that draw a dot beside a letter or a stroke through it, and one of each block of others.
        assertLeftOut("example\u0358com\u0338app")
        for (mark in (0x334..0x338) + listOf(0x358, 0x1ab0, 0x1dd3, 0x20d2, 0xfe20)) {
            assertLeftOut("example${signs(mark)}com")
        }
        // A Cyrillic letter in a Latin word, and the other way round.
        assertLeftOut("p\u0430y")
        assertLeftOut("\u0441\u0430yt")
    }

    @Test
    fun `markup, pictures and signs of other kinds are left out too, and not mended`() {
        val signs =
            listOf(
                "<b>New</b>",
                "&amp;",
                "**New**",
                "`New`",
                "[New](app)",
                "New!",
                """a "New" one""",
                "\u201cNew\u201d",
            )
        val others =
            listOf("New \ud83c\udf39", "\u2713 New", "5\u20ac", "a = b", "50%", "\u2460", "x\u00b2")
        (signs + others).forEach(::assertLeftOut)
        for (nothing in listOf("()", "- -", "3", "'")) assertLeftOut(nothing)
    }

    @Test
    fun `no line break of any kind is left in an entry, nor what shows nothing`() {
        for (ends in listOf("\n", "\r\n", "\r", "\n \n")) {
            assertEquals(listOf("one", "two"), plainLines("one${ends}two"))
        }
        for (breaks in listOf(0x0b, 0x0c, 0x85, 0x2028, 0x2029, 0x09, 0xa0)) {
            assertEquals(listOf("one two"), plainLines("one${signs(breaks)}two"))
        }
        for (nothing in listOf(0x00, 0x07, 0x200b, 0x200e, 0x202e, 0x2066, 0xfeff, 0xe0001)) {
            assertEquals(
                listOf("one two"),
                plainLines(" one${signs(nothing)}  two${signs(nothing)} "),
            )
        }
        assertEquals(emptyList<String>(), plainLines("\n \n\u0000"))
    }

    @Test
    fun `there are few of them and each is short`() {
        val many = List(99) { "New $it" }
        assertEquals(many.take(4), plainLines(many.joinToString("\n")))
        assertEquals(
            "one that is left out takes no place",
            many.take(4),
            plainLines("a.b\n".repeat(9) + many.joinToString("\n")),
        )

        assertEquals(listOf("word ".repeat(9) + "wor"), plainLines("word ".repeat(20)))
        assertEquals(listOf("a".repeat(48)), plainLines("a".repeat(200)))
        val roses = signs(0x20bb7).repeat(60)
        assertEquals("letters, not halves of them", listOf(roses.take(96)), plainLines(roses))
        assertLeftOut("word ".repeat(20) + "https://get.example")
        assertEquals(
            "too long to be looked through",
            listOf("New"),
            plainLines("New\n" + "word ".repeat(500_000)),
        )
    }

    @Test
    fun `any script is as good, also one that is written from the right`() {
        val entries =
            listOf(
                "\u0424\u043e\u0442\u043e \u0432 \u0441\u043e\u043e\u0431\u0449\u0435\u043d\u0438\u0438",
                "\u03a6\u03c9\u03c4\u03bf\u03b3\u03c1\u03b1\u03c6\u03af\u03b5\u03c2",
                "\u05ea\u05de\u05d5\u05e0\u05d5\u05ea \u05d1\u05d4\u05d5\u05d3\u05e2\u05d4",
                "\u0661\u0660 \u0635\u0648\u0631 (\u062c\u062f\u064a\u062f)",
                // A number in an Arabic word, and vowels written out.
                "\u0635\u0648\u0631\u0661\u0660",
                "\u0635\u064f\u0648\u064e\u0631\u064c",
                // Marks that belong to their letter: Hindi, Thai, Tamil and Burmese.
                "\u0938\u0902\u0926\u0947\u0936 \u092e\u0947\u0902 \u0924\u0938\u094d\u0935\u0940\u0930\u0947\u0902",
                "\u0e23\u0e39\u0e1b\u0e43\u0e19\u0e02\u0e49\u0e2d\u0e04\u0e27\u0e32\u0e21\u0e17\u0e35\u0e48",
                "\u0baa\u0b9f\u0b99\u0bcd\u0b95\u0bb3\u0bcd",
                "\u1001\u1031\u102b\u1004\u103a\u1038\u101c\u103b\u103e\u1031\u102c\u103a",
                // Japanese, Chinese and Korean, with Latin letters in the same word.
                "MCP\u30a2\u30d7\u30ea\u3068\u30d3\u30e5\u30fc",
                "\u6d88\u606f\u4e2d\u7684\u7167\u7247",
                "\uba54\uc2dc\uc9c0 \uc0ac\uc9c4",
                // Vietnamese with its marks apart, and a Hawaiian apostrophe that is a letter.
                "Tie\u0302\u0301ng Vie\u0323\u0302t",
                "Hawai\u02bbi",
            )
        entries.forEach(::assertStays)
    }

    @Test
    fun `marks are not piled on a letter, and none stands without one`() {
        assertStays("a\u0301\u0302\u0323b")
        assertLeftOut("a${"\u0301".repeat(4)}b")
        assertLeftOut("\u0301a")
        assertLeftOut("New \u0301")
        assertLeftOut("New-\u0301")
        // One of another script's, and one that draws a circle around its letter.
        assertLeftOut("a\u094d")
        assertLeftOut("a\u20dd")
        assertLeftOut("\u1001${"\u1031".repeat(7)}")
    }

    @Test
    fun `of the marks for any letter only those that words need may stand`() {
        val kinds =
            listOf(
                Character.NON_SPACING_MARK,
                Character.COMBINING_SPACING_MARK,
                Character.ENCLOSING_MARK,
            )
        val all =
            (0..Character.MAX_CODE_POINT)
                .filter { Character.getType(it).toByte() in kinds }
                .filter { UnicodeScript.of(it) == UnicodeScript.INHERITED }
        val accents = (0x300..0x36f) - (0x334..0x338) - 0x358
        val arabic = (0x64b..0x655) + 0x670
        val japanese = listOf(0x3099, 0x309a)
        assertEquals(accents + arabic + japanese, all.filter { isWords("a${signs(it)}") })
    }

    @Test
    fun `whatever a page says, no sign of an address is among it`() {
        val left = (0..Character.MAX_CODE_POINT).filter { isWords("a${signs(it)}") }
        assertTrue("${left.size}", left.size > 100)
        for (sign in listOf('.', '/', ':', '@', '\\', '#', '?', '%', '_', '<', '\n', '\u202e')) {
            assertFalse(sign.code in left)
        }
        assertEquals(
            SIGNS.toSet(),
            left
                .filterNot(Character::isLetterOrDigit)
                .filter {
                    Character.getType(it) !=
                        Character.NON_SPACING_MARK.toInt()
                }.map { it.toChar() }
                .toSet(),
        )
    }
}
