package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** That a host's list is taken as it is or not at all. */
class FileListTest {
    private val hash = "0123456789abcdef".repeat(4)
    private val good = "$hash assets/index-Bc1_x.js\n"

    private fun read(text: String) = FileList.read(text.toByteArray())

    private fun line(name: String) = "$hash $name\n"

    @Test
    fun `a list has each file with its hash`() {
        val other = "f".repeat(64)
        val text = "$good$other fonts/a.woff2\n"
        val list = checkNotNull(read(text))
        assertEquals(setOf("assets/index-Bc1_x.js", "fonts/a.woff2"), list.names)
        assertEquals(hash, list["assets/index-Bc1_x.js"])
        assertEquals(other, list["fonts/a.woff2"])
        assertNull(list["index.html"])
        assertEquals(text, list.written())
        assertEquals("a UI may be its root page alone", emptySet<String>(), read("")?.names)
    }

    @Test
    fun `a list with one broken line is none`() {
        val broken =
            listOf(
                good.dropLast(1),
                "$good\n",
                "\n$good",
                good.replace("\n", "\r\n"),
                " $good",
                good.drop(1),
                good.replace(" ", ""),
                good.replace(" ", "  "),
                good.replace(" ", "\t"),
                good.replace("abcdef", "ABCDEF"),
                good.replace("abcdef", "abcdeg"),
                "$hash\n",
                "$hash \n",
                "<!doctype html>\n",
                "\u0000",
            )
        for (text in broken) {
            assertNull(text, read(text))
            assertNull(
                text,
                read(line("a.js") + text + line("b.js")).takeIf { text.endsWith("\n") },
            )
        }
    }

    /** The first ones are those of the host's own test for `asset_path`. */
    @Test
    fun `a name that the host itself would refuse makes the list useless`() {
        val names =
            listOf(
                "../secret",
                "assets/../../x",
                "./index.html",
                "a//b",
                "a/",
                "%2e%2e/x",
                "a\\b",
                "a b",
                "/a",
                "/",
                ".",
                "..",
                "a/..",
                "a?b",
                "a#b",
                "a:b",
                "\u00e4.js",
                "\u0661.js",
                "a\u0000",
                "a".repeat(201),
            )
        for (name in names) assertNull(name, read(good + line(name)))
        assertNotNull(read(good + line("a".repeat(200))))
        assertNotNull(read(good + line("..a/.b/c..")))
    }

    @Test
    fun `the files that no list names make it useless`() {
        for (name in listOf("index.html", "fingerprint.txt", "files.txt")) {
            assertNull(name, read(good + line(name)))
        }
    }

    @Test
    fun `a name that comes twice makes the list useless`() {
        assertNull(read(good + good))
        assertNull(read(good + good.replace("0123", "3210")))
    }

    @Test
    fun `a list of too many files is none`() {
        val most = List(1_000) { line("part-$it.js") }.joinToString("")
        assertEquals(1_000, read(most)?.names?.size)
        assertNull(read(most + line("one-more.js")))
        assertNull(FileList.read(ByteArray(10_000_000) { 'a'.code.toByte() }))
    }

    @Test
    fun `only 64 small hexadecimal digits are a fingerprint`() {
        assertEquals(hash, Fingerprint.read(hash)?.hex)
        val none =
            listOf(null, "", "../..", hash.drop(1), "${hash}0", "$hash\n", hash.uppercase())
        for (text in none) assertNull(text, Fingerprint.read(text))
    }
}
