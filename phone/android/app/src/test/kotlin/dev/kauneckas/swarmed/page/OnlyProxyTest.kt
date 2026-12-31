package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

/** When the one proxy is set, and when it is left as it is because WebView goes by that already. */
class OnlyProxyTest {
    /** Each time that it was set: to what is asked straight, and who hears that it is. */
    private val sets = mutableListOf<Pair<Set<String>, (Boolean) -> Unit>>()
    private val proxy = OnlyProxy { rules, done -> sets += rules to done }
    private val way = WayOut(proxy, Runnable::run) {}

    /** What each call heard, in order. */
    private val heard = mutableListOf<Boolean>()

    @Before
    fun shutOff() {
        proxy.setAnew {}
        answers(0, isSet = true)
    }

    @Test
    fun `what WebView goes by already is not set again`() {
        opens()
        assertEquals(1, sets.size)
        opens(ONE)
        answers(1, isSet = true)
        opens(ONE)
        assertEquals(2, sets.size)
        assertEquals(listOf(true, true, true), heard)
    }

    @Test
    fun `what WebView did not do is set again, for whoever asks for the same`() {
        opens(ONE)
        answers(1, isSet = false)
        opens(ONE)
        assertEquals(setOf(ONE.rule), sets[2].first)
        answers(2, isSet = true)
        opens()
        answers(3, isSet = false)
        opens()
        assertEquals(emptySet<String>(), sets[4].first)
        answers(4, isSet = true)
        assertEquals(listOf(false, true, false, true), heard)
    }

    @Test
    fun `what WebView has not answered yet is set again`() {
        opens(ONE)
        opens(ONE)
        assertEquals(3, sets.size)
        assertEquals("nobody hears that it is so", 0, heard.size)
        opens()
        answers(1, isSet = true)
        answers(2, isSet = true)
        opens()
        assertEquals("one is still under way", 5, sets.size)
    }

    @Test
    fun `of two that overlap the later answer counts, and is made good if it is the wrong one`() {
        opens(ONE)
        opens()
        answers(1, isSet = true)
        answers(2, isSet = true)
        opens()
        assertEquals("they came in order", 3, sets.size)
        opens(ONE)
        opens()
        answers(4, isSet = true)
        answers(3, isSet = true)
        opens()
        assertEquals("the way may be open", 6, sets.size)
        assertEquals(emptySet<String>(), sets.last().first)
    }

    private fun opens(vararg reaches: Reach) = proxy.opens(way, reaches.toSet()) { heard += it }

    private fun answers(
        number: Int,
        isSet: Boolean,
    ) = sets[number].second(isSet)

    private companion object {
        val ONE = Reach("one.example.com", 443)
    }
}
