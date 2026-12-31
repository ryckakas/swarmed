package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.InternalException
import dev.kauneckas.swarmed.rust.generated.StartException
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLog
import dev.kauneckas.swarmed.rust.generated.Pushed as RustPushed

/** That whatever breaks at the border or in Rust says where, and nothing of what else it knows. */
@RunWith(RobolectricTestRunner::class)
class BreakingTest {
    @Test
    fun `a call with a case for it gives that`() {
        assertEquals(Broke("Kept.ask"), orBroke("Kept.ask", { it }) { throw broken() })
    }

    @Test
    fun `what goes on telling says as the last that it broke`() =
        runBlocking {
            val tells =
                flow {
                    emit(Broke("the first"))
                    throw broken()
                }
            val told = tells.orBroke("Kept.relays") { it }.toList()
            assertEquals(listOf(Broke("the first"), Broke("Kept.relays")), told)
        }

    @Test
    fun `a call that has to give something throws without the exception`() {
        val thrown =
            assertThrows(IllegalStateException::class.java) {
                orThrow("Phone.keep") { throw broken() }
            }
        assertEquals("Rust broke at Phone.keep", thrown.message)
        assertNull(thrown.cause)
    }

    @Test
    fun `a call that gives nothing leaves one line in the log`() {
        orLog("Kept.end") { throw broken() }
        assertOnlyLine("Rust broke at Kept.end")
    }

    @Test
    fun `a call that gives nothing and broke in Rust leaves the place in the log`() {
        orLog("Kept.end") { throw Broken.Broke("kept.rs:88") }
        assertOnlyLine("Rust broke at kept.rs:88")
    }

    @Test
    fun `a call that gives nothing and did not break leaves nothing in the log`() {
        orLog("Kept.end") {}
        assertEquals(emptyList<ShadowLog.LogItem>(), ShadowLog.getLogsForTag("Swarmed"))
    }

    @Test
    fun `a push that Rust broke on says that something waits, and leaves one line in the log`() {
        assertEquals(Pushed.SomethingWaits, pushSays { throw broken() })
        assertOnlyLine("Rust broke at Rust.pushed")
    }

    @Test
    fun `a push that is read leaves nothing in the log`() {
        assertEquals(Pushed.Sample, pushSays { RustPushed.Sample })
        assertEquals(emptyList<ShadowLog.LogItem>(), ShadowLog.getLogsForTag("Swarmed"))
    }

    @Test
    fun `a call about notices that broke is asked and has no answer`() {
        val done: PushDone = pushAsked("Kept.pushEnd", { it }) { throw broken() }
        assertEquals("Asked(Broke(place=Kept.pushEnd))", done.toString())
    }

    @Test
    fun `a system that refuses to start Rust is told in its own words`() {
        val told = StartException.Refused("Too many open files (os error 24)").told()
        assertEquals("Rust did not start: Too many open files (os error 24)", told.message)
        assertNull(told.cause)
    }

    @Test
    fun `a start that broke is told by its place`() {
        val told = StartException.Broke("calls.rs:88").told()
        assertEquals("Rust broke at calls.rs:88", told.message)
        assertNull(told.cause)
    }

    private fun assertOnlyLine(said: String) {
        val line = ShadowLog.getLogsForTag("Swarmed").single()
        assertEquals(said, line.msg)
        assertNull(line.throwable)
    }

    private fun broken() = InternalException("panicked at 192.0.2.1")
}
