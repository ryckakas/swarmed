package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the word that the page has for its field is good, and for what. */
class FieldWordTest {
    private var now = 1_000L
    private val word = FieldWord { now }

    private fun field(its: String) = listOf("image/*", "application/x-swarmed-$its")

    @Test
    fun `it is good for one field`() {
        val field = field(word.next())
        assertTrue(word.isIn(field))
        assertFalse(word.isIn(field))
    }

    @Test
    fun `it is good for three seconds, by a clock that nobody sets`() {
        val first = word.next()
        now += 2_999
        assertTrue(word.isIn(field(first)))
        val second = word.next()
        now += 3_000
        assertFalse(word.isIn(field(second)))
        now -= 3_000
        assertFalse("not even once more", word.isIn(field(second)))
    }

    @Test
    fun `the next one takes its place, and once it has gone there is none`() {
        val (first, second) = word.next() to word.next()
        assertFalse(word.isIn(field(first)))
        word.goes()
        assertFalse(word.isIn(field(second)))
        assertFalse("before there is any", FieldWord { now }.isIn(field("")))
    }

    @Test
    fun `nothing but the two entries counts, and a wrong one leaves the word to the page`() {
        val its = word.next()
        val right = field(its)
        val others =
            listOf(
                emptyList(),
                right.take(1),
                right.drop(1),
                right.reversed(),
                right + right.last(),
                right + "image/png",
                right + "",
                listOf("*/*", right.last()),
                listOf(right.joinToString(",")),
                field(its.uppercase()),
                field("$its "),
                field(its.dropLast(1)),
                field(""),
            )
        for (accepts in others) assertFalse("$accepts", word.isIn(accepts))
        assertTrue(word.isIn(right))
    }

    @Test
    fun `each is another, of small letters and digits, and there are more than anybody can try`() {
        val all = List(1_000) { word.next() }
        assertEquals(all.size, all.toSet().size)
        val signs = all.flatMap(String::toList).toSet()
        assertEquals(('a'..'z').toSet() + ('0'..'9'), signs)
        val bits = all.minOf(String::length) * Math.log(signs.size.toDouble()) / Math.log(2.0)
        assertTrue("$bits bits", bits >= 128)
    }
}
