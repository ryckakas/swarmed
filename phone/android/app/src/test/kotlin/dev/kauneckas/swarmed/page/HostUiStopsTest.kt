package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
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
import kotlin.time.Duration.Companion.seconds

/** When the app tries again, when it stops, and what it says of a host that has nothing to show. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class HostUiStopsTest : StartsUi() {
    @Test
    fun `a lost link is no try, and is tried again for as long as it takes`() =
        started { app ->
            val lost =
                listOf(
                    AskFailed.NotSent,
                    AskFailed.NoAnswer,
                    AskFailed.NotDone,
                    AskFailed.AnswerGone,
                ) +
                    AskFailed.NotPaired + Asked.Answered(MadeUpUi.refusal(503))
            val host = ScriptedUiHost(one).apply { comes() }
            var tries = 0
            host.instead = { lost[tries++ % lost.size] }
            app.follows(host)
            passes()
            assertTrue("$tries tries in an hour", tries in 60..130)
            assertEquals(Latest.Coming, app.ui.latest.value)
            host.instead = { null }
            advanceTimeBy(31.seconds)
            assertEquals(Latest.Whole, app.ui.latest.value)
        }

    @Test
    fun `a file with a wrong hash is never handed out, and the app stops after three tries`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            val wrong = "/font.woff2"
            val other = MadeUpUi.answer("something else".toByteArray(), "font/woff2")
            host.instead = { path -> Asked.Answered(other).takeIf { path == wrong } }
            app.follows(host)
            val page = app.opens()
            val waits = page.asks(wrong)
            assertFalse(waits.isDone)
            passes()
            assertEquals(3, host.askedSince().count { it == wrong })
            assertEquals(Latest.Unsettled, app.ui.latest.value)
            assertFalse("a new page would not get all of it", app.ui.opens.value)
            assertNull(waits.get(10, TimeUnit.SECONDS))
            assertNull(page.file(wrong))
            assertTrue(page.cutOff.value)

            passes()
            assertEquals("it has stopped", emptyList<String>(), host.asked)
            app.ui.tryAgain()
            passes()
            assertEquals(3, host.askedSince().count { it == wrong })
            host.instead = { null }
            host.goes()
            runCurrent()
            assertEquals(Latest.Unknown, app.ui.latest.value)
            host.comes()
            runCurrent()
            assertEquals("the next link has it try again", Latest.Whole, app.ui.latest.value)
            assertTrue("it went without a file", page.cutOff.value)
            assertFalse(
                app
                    .opens()
                    .also { it.assertAllOf(one) }
                    .cutOff.value,
            )
        }

    @Test
    fun `three tries count whichever versions they were for`() =
        started { app ->
            val host = ScriptedUiHost(one)
            host.instead = { path ->
                if (path == "/$ROOT_PAGE") Asked.Answered(MadeUpUi.refusal(404)) else null
            }
            app.follows(host)
            for (ui in listOf(one, two)) {
                host.comes(ui)
                runCurrent()
                assertEquals(Latest.Coming, app.ui.latest.value)
                // A link that is only lost neither counts nor starts anew.
                host.goes()
                runCurrent()
            }
            host.comes(three)
            runCurrent()
            assertEquals(Latest.Unsettled, app.ui.latest.value)
        }

    @Test
    fun `what the host cannot have meant counts as a try`() {
        val good = one.answers("/$ROOT_PAGE")
        val noHeader = MadeUpUi.answer(good.body, "text/html\r\nSet-Cookie: a=b")
        val answers =
            listOf(
                noHeader,
                MadeUpUi.refusal(404),
                MadeUpUi.refusal(302),
            ).map { Asked.Answered(it) } +
                AskFailed.NotUnderstood + AskFailed.Refused(400, "words") + Broke("asking.rs:1")
        for (answer in answers) {
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                host.instead = { path -> answer.takeIf { path == "/$ROOT_PAGE" } }
                app.follows(host)
                passes()
                assertEquals("$answer", Latest.Unsettled, app.ui.latest.value)
                assertFalse(app.ui.opens.value)
            }
        }
    }

    @Test
    fun `an older whole version stays the page's while a newer one does not settle`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            host.instead = { path ->
                Asked.Answered(one.answers(path)).takeIf { path == "/assets/main.js" }
            }
            host.comes(two)
            runCurrent()
            assertEquals(Latest.Coming, app.ui.latest.value)
            app.opens().assertAllOf(one)
            passes()
            assertEquals(Latest.Unsettled, app.ui.latest.value)
            assertTrue(app.ui.opens.value)
            app.opens().assertAllOf(one)
        }

    private fun up(ui: String?) = Standing.Up(Welcome("0.4.40", listOf(1u), ui), Way.Direct)

    @Test
    fun `a host without a UI cannot show a page`() =
        started { app ->
            val host = ScriptedUiHost(one)
            app.follows(host)
            for (ui in listOf(null, "", "../../hosts", one.fingerprint.uppercase())) {
                host.link.value = up(ui)
                runCurrent()
                assertEquals(Latest.CannotShow, app.ui.latest.value)
                assertFalse(app.ui.opens.value)
            }
            assertEquals(emptyList<String>(), host.asked)
            assertEquals(
                emptyList<String>(),
                temporary.root
                    .list()
                    .orEmpty()
                    .toList(),
            )
            host.comes()
            runCurrent()
            assertEquals(Latest.Whole, app.ui.latest.value)
        }

    @Test
    fun `a host without a list cannot show a page`() {
        val none =
            listOf(
                MadeUpUi.refusal(404),
                // What the desktop app says to every path that has no file.
                one.answers("/$ROOT_PAGE"),
            )
        for (answer in none) {
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                host.instead = { path -> Asked.Answered(answer).takeIf { path == "/$LIST_FILE" } }
                app.follows(host)
                assertEquals(Latest.CannotShow, app.ui.latest.value)
                assertFalse(app.ui.opens.value)
                host.askedSince()
                passes()
                assertEquals("it asks no more", emptyList<String>(), host.asked)
                host.instead = { null }
                app.ui.tryAgain()
                runCurrent()
                assertEquals(Latest.Whole, app.ui.latest.value)
            }
            temporary.root
                .listFiles()
                .orEmpty()
                .forEach { it.deleteRecursively() }
        }
    }

    @Test
    fun `a broken list is a try, and three of them stop the app`() {
        for (list in listOf(one.list + one.list, one.list.dropLast(1), "no list")) {
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                val answer = Asked.Answered(MadeUpUi.answer(list.toByteArray(), "text/plain"))
                host.instead = { path -> answer.takeIf { path == "/$LIST_FILE" } }
                app.follows(host)
                assertEquals(Latest.Coming, app.ui.latest.value)
                passes()
                assertEquals(3, host.asked.count { it == "/$LIST_FILE" })
                assertEquals(Latest.Unsettled, app.ui.latest.value)
                assertFalse(app.ui.opens.value)
            }
        }
    }

    @Test
    fun `an updated host that has no list any more is not told to be updated for the old one`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path ->
                if (path == "/$LIST_FILE") host.ui = two
                Asked.Answered(MadeUpUi.refusal(404)).takeIf { path == "/$LIST_FILE" }
            }
            app.follows(host)
            assertEquals(Latest.Coming, app.ui.latest.value)
        }

    @Test
    fun `files that are too large together cannot be shown`() =
        started { app ->
            // Each is as large as one may be.
            val large = ByteArray(Fetching.LARGEST_FILE.toInt())
            val list = List(7) { "${sha256(large)} assets/large-$it.js\n" }.joinToString("")
            val host = ScriptedUiHost(one).apply { comes() }
            host.instead = { path ->
                val body = if (path == "/$LIST_FILE") list.toByteArray() else large
                val isOne = path == "/$LIST_FILE" || path.startsWith("/assets/large-")
                Asked.Answered(MadeUpUi.answer(body, "text/plain")).takeIf { isOne }
            }
            app.follows(host)
            assertEquals(Latest.CannotShow, app.ui.latest.value)
            assertFalse(app.ui.opens.value)
        }

    @Test
    fun `no answer is taken that is larger than it can be`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            app.follows(host)
            assertEquals(Latest.Whole, app.ui.latest.value)
            val limits = host.limits.toMap()
            assertEquals(1024L, limits["/$FINGERPRINT_FILE"])
            assertEquals(FileList.LONGEST, limits["/$LIST_FILE"])
            assertEquals(1024L * 1024, limits["/$ROOT_PAGE"])
            val others = limits - setOf("/$FINGERPRINT_FILE", "/$LIST_FILE", "/$ROOT_PAGE")
            assertEquals(one.listed.map { "/$it" }.toSet(), others.keys)
            assertEquals(setOf(8L * 1024 * 1024), others.values.toSet())
        }

    /** The room for all answers may be full just then, so that one says nothing of the file. */
    @Test
    fun `an answer that there was no room for is asked for three times before it is too large`() {
        for (path in listOf(FINGERPRINT_FILE, LIST_FILE, ROOT_PAGE, "assets/main.js")) {
            started { app ->
                val host = ScriptedUiHost(one).apply { comes() }
                host.instead = { AskFailed.TooLarge.takeIf { _ -> it == "/$path" } }
                app.follows(host)
                assertEquals(path, Latest.Coming, app.ui.latest.value)
                passes()
                assertEquals(3, host.askedSince().count { it == "/$path" })
                assertEquals(path, Latest.CannotShow, app.ui.latest.value)
                host.instead = { null }
                app.ui.tryAgain()
                runCurrent()
                assertEquals(path, Latest.Whole, app.ui.latest.value)
            }
            temporary.root
                .listFiles()
                .orEmpty()
                .forEach { it.deleteRecursively() }
        }
    }

    /** No build does that: a page would have files by two lists all the same. */
    @Test
    fun `a page never gets files by another list of the same version`() =
        started { app ->
            val host = ScriptedUiHost(one).apply { comes() }
            host.losesTheLinkAt(4 + 2)
            app.follows(host)
            val list = Asked.Answered(MadeUpUi.answer(two.list.toByteArray(), "text/plain"))
            host.instead = { path -> list.takeIf { path == "/$LIST_FILE" } }
            host.askedSince()
            host.comes()
            passes()
            assertEquals(Latest.Unsettled, app.ui.latest.value)
            assertEquals(emptySet<String>(), host.asked.toSet() - head.toSet())
        }
}
