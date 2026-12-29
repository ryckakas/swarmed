package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.hours

/** The pages of two hosts over the one bridge, of which only one host has a link at a time. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class TwoHostsTest : StartsPages() {
    /** A host that tells its events for as long as somebody listens, and how often one began to. */
    private class Tells(
        app: Bridged,
    ) {
        val says = MutableSharedFlow<Heard>()
        var listened = 0

        init {
            app.link.tells = says.onStart { listened++ }
        }
    }

    @Test
    fun `the events of the page that waits hold up no other's, and come once it is shown again`() =
        bridged { studio ->
            val den = studio.another()
            val (studios, dens) = Tells(studio) to Tells(den)
            val waiting = studio.opens()
            waiting.listens(1)
            studio.waits()
            waiting.listens(2)

            val seen = den.opens()
            seen.listens(1)
            dens.says.emit(Heard.Line(DEN))
            runCurrent()
            assertEquals("200 $DEN\n", seen.of(1))
            assertEquals("", waiting.of(2))

            den.waits()
            studio.isBack()
            studios.says.emit(Heard.Line(STUDIO))
            runCurrent()
            assertEquals("200 $STUDIO\n", waiting.of(2))
            assertEquals("no more came to the other", "200 $DEN\n", seen.of(1))
        }

    @Test
    fun `the events of the page that comes are there in whichever order the two hear of it`() {
        for (closesFirst in listOf(true, false)) {
            bridged { studio ->
                val den = studio.another().apply { waits() }
                val (goes, comes) = Tells(studio) to Tells(den)
                val (before, after) = studio.opens() to den.opens()
                before.listens(1)
                after.listens(1)
                assertEquals("without a link", 0, comes.listened)
                if (closesFirst) studio.waits()
                den.isBack()
                if (!closesFirst) studio.waits()
                goes.says.emit(Heard.Line(STUDIO))
                comes.says.emit(Heard.Line(DEN))
                runCurrent()
                assertEquals("200 $DEN\n", after.of(1))
                assertTrue(STUDIO !in after.of(1) && DEN !in before.of(1))
            }
        }
    }

    @Test
    fun `without a link events neither end nor try`() =
        bridged { app ->
            val host = Tells(app)
            val page = app.opens()
            app.waits()
            page.log.clear()
            page.listens(1)
            advanceTimeBy(1.hours)
            runCurrent()
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(0, host.listened)
        }

    @Test
    fun `without a link nothing is asked, and a press is told as not done`() =
        bridged { app ->
            val page = app.opens()
            app.waits()
            page.presses(1)
            page.reads(2)
            page.asks(3, "/api", "GET")
            page.asks(4, "/api/press", press = PRESS)
            assertEquals("void", page.pressOf(1))
            assertEquals(List(3) { "failed" }, (2L..4).map(page::of))
            assertEquals(emptyList<Any>(), app.link.asked)
            assertEquals(emptyList<Any>(), app.link.askedAfter)
        }

    @Test
    fun `of a press under way as the link goes nobody knows, until its page asks after it`() =
        bridged { studio ->
            val den = studio.another()
            studio.link.answers = { awaitCancellation() }
            val page = studio.opens()
            page.presses(1)
            page.reads(2)
            studio.waits()
            assertEquals("failed", page.of(1))
            assertEquals("failed", page.of(2))

            val others = den.opens()
            den.waits()
            studio.link.comesOf = { CameOf.Done(json(200, "7")) }
            studio.isBack()
            page.asks(3, "/api/press", press = PRESS)
            assertEquals("""200 {"press":"done","status":200,"answer":7}""", page.of(3))
            assertEquals("it was made once", 1, studio.link.asked.count { it.press == PRESS })
            assertEquals(listOf("standing"), others.log.map { it["type"] }.distinct())
        }

    @Test
    fun `an answer that comes after the link went reaches neither page`() =
        bridged { studio ->
            val den = studio.another()
            val came = CompletableDeferred<Asked>()
            studio.link.answers = { came.await() }
            val page = studio.opens()
            page.presses(1)
            studio.waits()
            val others = den.opens()
            others.log.clear()
            page.log.clear()
            came.complete(said("5"))
            runCurrent()
            assertEquals(emptyList<Any>(), page.log)
            assertEquals(emptyList<Any>(), others.log)
        }

    /** Its page was told that nobody knows, and may have heard from the host that it was not done. */
    @Test
    fun `a press that was still to be sent as the link went is not sent over the next one`() =
        bridged { app ->
            val host = CompletableDeferred<Asked>()
            app.link.answers = { host.await() }
            val page = app.opens()
            for (number in 1..Room.CALLS) page.presses(number.toLong(), press(number))
            page.presses(50, press(50))
            app.waits()
            app.isBack()
            host.complete(AskFailed.NoAnswer)
            runCurrent()
            assertEquals("failed", page.of(50))
            assertEquals(0, app.link.asked.count { it.press == press(50) })

            app.link.answers = { said("1") }
            page.presses(51, press(51))
            assertEquals("200 1", page.of(51))
        }

    @Test
    fun `one host that answers nothing holds up no call to the other`() =
        bridged { studio ->
            val den = studio.another()
            studio.link.answers = { awaitCancellation() }
            studio.link.comesOf = { awaitCancellation() }
            val waiting = studio.opens()
            for (id in 1L..Room.MOST_ASKS) waiting.presses(id, press(id))
            studio.waits()
            val page = den.opens()
            page.presses(1)
            page.asks(2, "/api/press", press = PRESS)
            assertEquals("200 null", page.of(1))
            assertEquals("""200 {"press":"not_done"}""", page.of(2))
        }

    @Test
    fun `what the page that waits has not taken leaves its room in memory to the other`() =
        bridged(SMALL_HEAP) { studio ->
            val den = studio.another()
            val most = Room.mostHeld(SMALL_HEAP)
            val large = "a".repeat(most.toInt() - 1_000)
            studio.link.answers = { said(large) }
            val waiting = studio.opens()
            waiting.takes = false
            waiting.reads(1)
            studio.waits()
            assertEquals(1, waiting.told("failed").size)
            den.opens().asks(1, "/api", "GET")
            assertEquals(
                most,
                den.link.asked
                    .single()
                    .atMost,
            )
        }

    private companion object {
        const val DEN = """{"from":"den"}"""
        const val STUDIO = """{"from":"studio"}"""
        const val SMALL_HEAP = 128L * 1024 * 1024
    }
}
