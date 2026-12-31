package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.util.Collections
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executor
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/** When the way out for MCP apps is open, and to where. What it holds shows on a device alone. */
class WayOutTest {
    /** Each time that the proxy was set: to what is asked straight, and who hears that it is. */
    private val sets: MutableList<Pair<Set<String>, (Boolean) -> Unit>> =
        Collections.synchronizedList(mutableListOf())
    private var isHeld = false
    private var works = true
    private val proxy =
        OnlyProxy { rules, done ->
            sets += rules to done
            if (!isHeld) done(works)
        }
    private var isLetOut = false
    private val way by lazy { way { isLetOut = it } }

    /** What Android's main thread has not come to yet, while [isStuck]. */
    private val waits = mutableListOf<Runnable>()
    private var isStuck = false

    /** As in the app, which sets the proxy before there is any WebView. */
    @Before
    fun shutOff() {
        proxy.setAnew {}
        sets.clear()
    }

    private fun way(
        longest: Duration = 10.seconds,
        lets: (Boolean) -> Unit,
    ): WayOut {
        val main = Executor { if (isStuck) waits += it else it.run() }
        return WayOut(proxy, main, longest, lets).also { it.begins(1) }
    }

    @Test
    fun `it opens to what the apps in the page declared, together`() {
        assertTrue(way.opens(setOf(ONE), load = 1))
        assertStraight(ONE)
        assertTrue(way.opens(setOf(OTHER), load = 1))
        assertStraight(ONE, OTHER)
        assertTrue(isLetOut && way.leadsTo(TO_ONE) && way.leadsTo(TO_OTHER))
        assertFalse(way.leadsTo("https://third.example.com/"))
    }

    @Test
    fun `a view opens nothing, and nothing is set anew for it`() {
        assertTrue(way.opens(emptySet(), load = 1))
        assertFalse(isLetOut)
        assertEquals(0, sets.size)
    }

    @Test
    fun `it shuts as the page loads anew, and an app of the load before opens nothing`() {
        way.opens(setOf(ONE), load = 1)
        way.begins(2)
        assertShut()
        assertFalse(way.opens(setOf(ONE), load = 1))
        assertShut()
        assertTrue(way.opens(setOf(OTHER), load = 2))
        assertStraight(OTHER)
        assertFalse(way.leadsTo(TO_ONE))
    }

    @Test
    fun `it is shut as long as another host is shown, and no app opens it then`() {
        way.opens(setOf(ONE), load = 1)
        way.isShown(false)
        assertShut()
        assertFalse(way.opens(setOf(OTHER), load = 1))
        assertShut()
        way.isShown(true)
        assertStraight(ONE)
        assertTrue(isLetOut && way.leadsTo(TO_ONE) && !way.leadsTo(TO_OTHER))
    }

    @Test
    fun `it is shut for good once its WebView is gone`() {
        way.opens(setOf(ONE), load = 1)
        way.close()
        assertShut()
        assertFalse(way.opens(setOf(ONE), load = 1))
        way.isShown(true)
        assertShut()
    }

    @Test
    fun `an app is shown only once the proxy is set`() {
        isHeld = true
        val opened = later { way.opens(setOf(ONE), load = 1) }
        sets.waitsFor(1)
        assertFalse(opened.isDone || isLetOut || way.leadsTo(TO_ONE))
        sets.last().second(true)
        assertTrue(opened.get(5, TimeUnit.SECONDS))
        assertTrue(isLetOut && way.leadsTo(TO_ONE))
    }

    @Test
    fun `what was shut while the proxy was being set stays shut`() {
        for (shuts in SHUT) {
            var isLet = false
            val way = way { isLet = it }
            sets.clear()
            isHeld = true
            val opened = later { way.opens(setOf(ONE), load = 1) }
            sets.waitsFor(1)
            shuts(way)
            sets.toList().forEach { (_, done) -> done(true) }
            assertFalse(opened.get(5, TimeUnit.SECONDS))
            assertFalse(isLet || way.leadsTo(TO_ONE))
            assertEquals(emptySet<String>(), sets.last().first)
        }
    }

    @Test
    fun `a proxy that cannot be set opens nothing`() {
        works = false
        assertFalse(way.opens(setOf(ONE), load = 1))
        assertFalse(isLetOut || way.leadsTo(TO_ONE))
        assertStraight()
        val throws = OnlyProxy { _, _ -> error("no") }
        val other = WayOut(throws, Runnable::run) { isLetOut = it }.also { it.begins(1) }
        assertFalse(other.opens(setOf(ONE), load = 1))
        assertFalse(isLetOut || other.leadsTo(TO_ONE))
    }

    @Test
    fun `an app that got no way out leaves none behind, and may be asked for again`() {
        works = false
        assertFalse(way.opens(setOf(ONE), load = 1))
        works = true
        assertTrue(way.opens(setOf(OTHER), load = 1))
        assertStraight(OTHER)
        assertFalse(way.leadsTo(TO_ONE))
        assertTrue(way.opens(setOf(ONE), load = 1))
        assertStraight(ONE, OTHER)
        assertTrue(isLetOut && way.leadsTo(TO_ONE))
    }

    @Test
    fun `a way that could not be shut is shut by whatever comes next`() {
        for (next in SHUT) {
            works = true
            val way = way { isLetOut = it }
            way.opens(setOf(ONE), load = 1)
            works = false
            way.begins(2)
            assertFalse(isLetOut || way.leadsTo(TO_ONE))
            works = true
            sets.clear()
            next(way)
            assertEquals(1, sets.size)
            assertStraight()
        }
    }

    @Test
    fun `an app that was refused after a while opens nothing as its turn comes`() {
        val way = way(longest = 50.milliseconds) { isLetOut = it }
        isStuck = true
        assertFalse(way.opens(setOf(ONE), load = 1))
        isStuck = false
        waits.forEach(Runnable::run)
        assertEquals("nothing is set for it", 0, sets.size)
        assertFalse(isLetOut || way.leadsTo(TO_ONE))
        way.isShown(false)
        way.isShown(true)
        assertShutIn(way)
    }

    @Test
    fun `an app that was refused while the proxy was being set opens nothing after that`() {
        val way = way(longest = 50.milliseconds) { isLetOut = it }
        isHeld = true
        assertFalse(way.opens(setOf(ONE), load = 1))
        assertEquals(listOf(setOf(ONE.rule), emptySet()), sets.map { it.first })
        sets.toList().forEach { (_, done) -> done(true) }
        assertShutIn(way)
    }

    /** The answer comes after the app was refused, and before the main thread has heard of that. */
    @Test
    fun `an app that was refused opens nothing in the moment before that is seen to`() {
        val way = way(longest = 50.milliseconds) { isLetOut = it }
        isHeld = true
        val opened = later { way.opens(setOf(ONE), load = 1) }
        sets.waitsFor(1)
        isStuck = true
        assertFalse(opened.get(5, TimeUnit.SECONDS))
        sets.single().second(true)
        assertFalse(isLetOut || way.leadsTo(TO_ONE))
        isStuck = false
        waits.forEach(Runnable::run)
        assertShutIn(way)
    }

    @Test
    fun `an app that was refused takes nothing from one that declared the same`() {
        way.opens(setOf(OTHER), load = 1)
        sets.clear()
        isHeld = true
        val refused = later { way.opens(setOf(ONE, OTHER), load = 1) }
        sets.waitsFor(1)
        val shown = later { way.opens(setOf(ONE), load = 1) }
        sets.waitsFor(2)
        sets[0].second(false)
        assertFalse(refused.get(5, TimeUnit.SECONDS))
        assertStraight(ONE, OTHER)
        sets[1].second(true)
        assertTrue(shown.get(5, TimeUnit.SECONDS))
        assertTrue(isLetOut && way.leadsTo(TO_ONE) && way.leadsTo(TO_OTHER))
    }

    /** As a WebView is made for the next page, or for one that ended while it waited. */
    @Test
    fun `what is set anew leaves open what the shown page has, and one page shuts no other's`() {
        val waits = way {}
        way.opens(setOf(ONE), load = 1)
        proxy.setAnew {}
        assertStraight(ONE)
        waits.isShown(false)
        waits.close()
        assertStraight(ONE)
        assertTrue(way.leadsTo(TO_ONE))
    }

    private fun assertStraight(vararg reaches: Reach) =
        assertEquals(reaches.map { it.rule }.toSet(), sets.last().first)

    private fun assertShut() = assertShutIn(way)

    private fun assertShutIn(way: WayOut) {
        sets.lastOrNull()?.let { (rules, _) -> assertEquals(emptySet<String>(), rules) }
        assertFalse(isLetOut || way.leadsTo(TO_ONE) || way.leadsTo(TO_OTHER))
    }

    private fun <T> later(does: () -> T): CompletableFuture<T> =
        CompletableFuture<T>().also { future -> Thread { future.complete(does()) }.start() }

    private fun List<*>.waitsFor(size: Int) {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)
        while (this.size < size && System.nanoTime() < end) Thread.sleep(1)
        assertEquals(size, this.size)
    }

    private companion object {
        /** Whatever shuts the way of a page that was shown. */
        val SHUT: List<(WayOut) -> Unit> =
            listOf({ it.isShown(false) }, { it.begins(number = 3) }, { it.close() })
        val ONE = Reach("one.example.com", 443)
        val OTHER = Reach("*.other.example.com", 8443)
        const val TO_ONE = "https://one.example.com/a"
        const val TO_OTHER = "https://a.other.example.com:8443/"
    }
}
