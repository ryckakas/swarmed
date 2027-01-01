package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.share.Drawn
import dev.kauneckas.swarmed.share.SharedImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which requests for an image that another app shared get one. */
class ShareWordsTest {
    private val words = ShareWords()
    private var drawn = 0

    private fun image(does: () -> Unit = {}): Pair<Drawn, SharedImage> {
        val its = Drawn.Anew(ByteArray(1))
        return its to
            SharedImage {
                drawn++
                does()
                its
            }
    }

    private fun opens(
        vararg images: SharedImage,
        isStill: () -> Boolean = { true },
    ) = words.opens(images.toList(), isStill).map {
        assertTrue(it, it.startsWith("/share/"))
        it.removePrefix("/share/")
    }

    @Test
    fun `each word gets its own image, once, in any order`() {
        val (one, first) = image()
        val (another, second) = image()
        val its = opens(first, second)
        assertEquals("nothing is drawn before it is asked for", 0, drawn)
        assertSame(another, words.image(its[1]))
        assertSame(one, words.image(its[0]))
        for (word in its) assertNull(words.image(word))
        assertEquals(2, drawn)
    }

    @Test
    fun `no other word gets anything, and none takes anything from the right one`() {
        val (one, image) = image()
        assertNull(words.image(""))
        val word = opens(image).single()
        for (wrong in listOf("", "$word/", word.uppercase(), word.drop(1), "/share/$word")) {
            assertNull(wrong, words.image(wrong))
        }
        assertEquals(0, drawn)
        assertSame(one, words.image(word))
    }

    @Test
    fun `words are at random, and new each time`() {
        val image = image().second
        val all = List(200) { opens(image, image) }.flatten()
        assertEquals(400, all.toSet().size)
        assertTrue(all.all { it.matches(Regex("[a-z0-9]{25}")) })
    }

    @Test
    fun `they go with the next ones, and as they are taken back`() {
        val (one, image) = image()
        val before = opens(image, image)
        val now = opens(image, image)
        assertNull(words.image(before[0]))
        assertSame(one, words.image(now[0]))
        words.goes()
        assertNull(words.image(now[1]))
        assertEquals(1, drawn)
    }

    /** Another host may be shown while an image is drawn, or the user drops the share. */
    @Test
    fun `an image that is being drawn as they go is not given`() {
        val going = image { words.goes() }.second
        assertNull(words.image(opens(going).single()))
        val (_, image) = image()
        val replaced = image { opens(image) }.second
        assertNull(words.image(opens(replaced).single()))
        var isStill = true
        val dropped = image { isStill = false }.second
        assertNull(words.image(opens(dropped) { isStill }.single()))
        assertEquals(3, drawn)
    }
}
