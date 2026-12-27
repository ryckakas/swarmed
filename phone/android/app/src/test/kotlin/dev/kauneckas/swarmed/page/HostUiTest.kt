package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.TimeUnit

/** What a page gets while versions of the UI come and go, and that it is never of two of them. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class HostUiTest : StartsUi() {
    @Test
    fun `without a link and with nothing kept there is no page`() =
        started { app ->
            assertFalse(app.ui.opens.value)
            assertNull(app.ui.open())
            app.follows(ScriptedUiHost(one))
            assertFalse(app.ui.opens.value)
            assertNull(app.ui.open())
            assertEquals(Latest.Unknown, app.ui.latest.value)
        }

    @Test
    fun `a version is fetched between two looks at its fingerprint, then a page has all of it`() =
        started { app ->
            val host = ScriptedUiHost(one)
            app.follows(host)
            host.comes()
            runCurrent()
            assertEquals(Latest.Whole, app.ui.latest.value)
            assertTrue(app.ui.opens.value)
            assertEquals(head, host.asked.take(4))
            assertEquals(
                one.listed.map { "/$it" },
                host.asked
                    .drop(4)
                    .dropLast(1)
                    .sorted(),
            )
            assertEquals("/$FINGERPRINT_FILE", host.askedSince().last())
            app.opens().assertAllOf(one)
            assertEquals("all of it came from the disk", emptyList<String>(), host.asked)
        }

    @Test
    fun `the next start has the page at once, without a link`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host).cancel()
            runCurrent()
            val next = start()
            assertTrue(next.ui.opens.value)
            assertEquals(Latest.Unknown, next.ui.latest.value)
            next.opens().assertAllOf(one)
            host.askedSince()
            next.follows(host)
            assertEquals(Latest.Whole, next.ui.latest.value)
            assertEquals("nothing of a whole version is fetched", emptyList<String>(), host.asked)
        }

    @Test
    fun `on the first visit a page gets each file as it arrives, and first those it asks for`() =
        started { app ->
            val gates = mutableMapOf<String, CompletableDeferred<Unit>>()
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path ->
                if (path.removePrefix("/") in one.listed) {
                    gates.getOrPut(path, ::CompletableDeferred).await()
                }
                null
            }
            app.follows(host)
            assertEquals("the head, and a few files at a time", 4 + 4, host.asked.size)
            assertEquals(Latest.Coming, app.ui.latest.value)
            val page = app.opens()
            assertEquals("index.html of one", page.text("/"))

            val last = "/" + one.listed.last()
            assertFalse(last in host.asked)
            val asked = page.asks(last)
            val second = page.asks("/" + one.listed[7])
            assertFalse(asked.isDone)
            gates.getValue(host.asked[4]).complete(Unit)
            runCurrent()
            assertEquals("it goes before all others", last, host.asked.last())
            gates.getValue(last).complete(Unit)
            runCurrent()
            assertEquals("font.woff2 of one", asked.get(10, TimeUnit.SECONDS))
            assertEquals("/" + one.listed[7], host.asked.last())
            assertFalse(second.isDone)
            assertEquals(Latest.Coming, app.ui.latest.value)
            host.instead = { null }
            gates.values.forEach { it.complete(Unit) }
            runCurrent()
            assertEquals("${one.listed[7]} of one", second.get(10, TimeUnit.SECONDS))
            assertEquals(Latest.Whole, app.ui.latest.value)
            assertEquals("it is no newer one", emptyList<String>(), hears(page))
            page.assertAllOf(one)
        }

    @Test
    fun `no page begins before the root page and the list are known to be of one version`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            var asks = 0
            host.instead = {
                if (++asks <= 4) assertNull("at ask $asks", app.ui.open())
                null
            }
            app.follows(host)
            assertTrue(asks > 4)
        }

    @Test
    fun `a name that is not in the list is not there, and the host is not asked`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            val page = app.opens()
            host.askedSince()
            val none =
                listOf("", "//", "/$FINGERPRINT_FILE", "/$LIST_FILE", "/api", "/assets", "/whole") +
                    listOf("/../whole", "/assets/two.js", "//index.html", "/index.html/")
            for (path in none) assertNull(path, page.file(path))
            assertEquals(emptyList<String>(), host.asked)
            assertEquals(Latest.Whole, app.ui.latest.value)
        }

    /** The fault that would hurt most: a page of one version that runs with a file of another. */
    @Test
    fun `a host that is updated between any two answers never mixes two versions`() {
        val all = 4 + one.listed.size + 1
        for (count in 0..all) {
            temporary.root
                .listFiles()
                .orEmpty()
                .forEach { it.deleteRecursively() }
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                host.instead = {
                    if (host.asked.size > count) host.ui = two
                    null
                }
                app.follows(host)
                val before = app.ui.open()
                // The link says it a moment later.
                host.comes(two)
                runCurrent()
                assertEquals("after $count", Latest.Whole, app.ui.latest.value)
                app.opens().assertAllOf(two)
                if (before != null) {
                    assertEquals(one.fingerprint, before.ui)
                    for ((name, bytes) in one.files) {
                        val got = before.asks("/$name").get(10, TimeUnit.SECONDS)
                        assertTrue("$name after $count", got == null || got == String(bytes))
                    }
                    assertEquals(listOf(two.fingerprint), hears(before))
                    before.close()
                    runCurrent()
                }
                assertEquals(setOf(two.fingerprint), versions())
            }
        }
    }

    @Test
    fun `a try that a lost link broke off is taken up where it was, but for the root page`() {
        val all = 4 + one.listed.size + 1
        for (count in 0 until all) {
            temporary.root
                .listFiles()
                .orEmpty()
                .forEach { it.deleteRecursively() }
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                host.losesTheLinkAt(count)
                app.follows(host)
                assertEquals(Latest.Unknown, app.ui.latest.value)
                assertFalse("half a version is for no new page now", app.ui.opens.value)
                val answered = host.askedSince().take(count)

                host.instead = { null }
                host.comes()
                runCurrent()
                assertEquals("after $count", Latest.Whole, app.ui.latest.value)
                assertEquals(head, host.asked.take(4))
                val fetched = answered.drop(4)
                assertEquals(one.listed.size - fetched.size, host.asked.size - 5)
                assertEquals(
                    emptySet<String>(),
                    fetched.toSet() intersect
                        host.asked
                            .drop(4)
                            .dropLast(1)
                            .toSet(),
                )
                app.opens().assertAllOf(one)
            }
        }
    }

    @Test
    fun `a page that waits for a file gets it once the link is back`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.losesTheLinkAt(4 + 2)
            app.follows(host)
            host.goes()
            host.instead = { path -> if (path == "/font.woff2") AskFailed.NoAnswer else null }
            host.comes()
            runCurrent()
            val page = app.opens()
            val waits = page.asks("/font.woff2")
            host.goes()
            runCurrent()
            assertFalse(waits.isDone)
            host.instead = { null }
            host.comes()
            runCurrent()
            assertEquals("font.woff2 of one", waits.get(10, TimeUnit.SECONDS))
        }

    @Test
    fun `a page says that a newer version is there only once all of that is`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            val page = app.opens()
            val heard = hears(page)
            host.instead = {
                assertEquals(emptyList<String>(), heard)
                assertEquals(one.fingerprint, app.opens().also(OpenPage::close).ui)
                null
            }
            host.comes(two)
            runCurrent()
            assertEquals(listOf(two.fingerprint), heard)
            assertNull(app.opens().newer.value)

            // A page in the background may look only much later, and after the link is gone.
            host.goes()
            passes()
            assertEquals(two.fingerprint, page.newer.value)
            assertEquals(heard, hears(page))
            assertFalse(page.cutOff.value)
        }

    @Test
    fun `a page that began before all was there is told when the rest does not come any more`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path -> AskFailed.NoAnswer.takeIf { path == "/font.woff2" } }
            app.follows(host)
            val page = app.opens()
            passes()
            host.goes()
            passes()
            assertFalse("the link may come back", page.cutOff.value)

            // Nothing of the next version is here yet.
            host.instead = { path -> AskFailed.NoAnswer.takeIf { path != "/$FINGERPRINT_FILE" } }
            host.comes(two)
            runCurrent()
            assertTrue(page.cutOff.value)
            assertNull(page.newer.value)
            assertFalse("there is no other page yet", app.ui.opens.value)
            assertNull(page.file("/font.woff2"))
            assertEquals("assets/main.js of one", page.text("/assets/main.js"))

            host.instead = { path -> AskFailed.NoAnswer.takeIf { path == "/font.woff2" } }
            passes()
            val next = app.opens()
            assertEquals(two.fingerprint, next.ui)
            assertFalse(next.cutOff.value)
            host.instead = { null }
            passes()
            assertEquals(two.fingerprint, page.newer.value)
            assertFalse(next.cutOff.value)
            next.assertAllOf(two)
            host.comes(one)
            runCurrent()
            assertTrue("it stays cut off, whatever comes", page.cutOff.value)
            assertFalse("one that has all of its files never is", next.cutOff.value)
        }

    @Test
    fun `a version in use keeps all of its files while two newer ones come`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            val page = app.opens()
            val heard = hears(page)
            host.comes(two)
            runCurrent()
            assertEquals(setOf(one.fingerprint, two.fingerprint), versions())
            host.comes(three)
            runCurrent()
            assertEquals(listOf(two.fingerprint, three.fingerprint), heard)
            assertEquals(setOf(one.fingerprint, three.fingerprint), versions())
            page.assertAllOf(one)

            val next = app.opens()
            next.assertAllOf(three)
            page.close()
            page.close()
            runCurrent()
            assertEquals(setOf(three.fingerprint), versions())
            assertNull(page.file("/"))
            next.close()
            runCurrent()
            assertEquals("the newest stays", setOf(three.fingerprint), versions())
        }

    @Test
    fun `a host that goes back to an older version has that one shown again, also after a start`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            val old = app.opens()
            host.comes(two)
            runCurrent()
            val page = app.opens()
            host.askedSince()
            host.comes(one)
            runCurrent()
            assertEquals("all of it is still here", emptyList<String>(), host.asked)
            assertEquals(listOf(one.fingerprint), hears(page))
            assertEquals(emptyList<String>(), hears(old))
            app.opens().assertAllOf(one)
            start().opens().assertAllOf(one)
        }

    @Test
    fun `a page that is closed waits for nothing any more`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path ->
                if (path == "/font.woff2") CompletableDeferred<Asked>().await() else null
            }
            app.follows(host)
            val page = app.opens()
            val waits = page.asks("/font.woff2")
            assertFalse(waits.isDone)
            page.close()
            assertNull(waits.get(10, TimeUnit.SECONDS))
            assertNull("also for what is here", page.file("/"))
        }

    @Test
    fun `a page waits for nothing of a version that the host no longer has`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path -> AskFailed.NoAnswer.takeIf { path == "/font.woff2" } }
            app.follows(host)
            val waits = listOf(app.opens(), app.opens()).map { it.asks("/font.woff2") }
            host.instead = { CompletableDeferred<Asked>().await() }
            host.comes(two)
            runCurrent()
            for (wait in waits) assertNull(wait.get(10, TimeUnit.SECONDS))
        }

    @Test
    fun `only one link is followed at a time`() =
        started { app ->
            val first = ScriptedUiHost(one).apply { comes() }
            val following = app.follows(first)
            val second = ScriptedUiHost(two).apply { comes() }
            app.follows(second)
            assertEquals(emptyList<String>(), second.asked)
            following.cancel()
            runCurrent()
            app.opens().assertAllOf(two)
        }
}
