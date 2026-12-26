package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.generated.InternalException
import dev.kauneckas.swarmed.rust.generated.StartException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.shadows.ShadowLog

/** That whatever breaks at the border or in Rust says where, and nothing of what else it knows. */
@RunWith(RobolectricTestRunner::class)
class BreakingTest {
    @Test
    fun `a call with a case for it gives that`() {
        assertEquals(Broke("Kept.ask"), orBroke("Kept.ask", { it }) { throw broken() })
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
        val line = ShadowLog.getLogsForTag("Swarmed").single()
        assertEquals("Rust broke at Kept.end", line.msg)
        assertNull(line.throwable)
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

    private fun broken() = InternalException("panicked at 192.0.2.1")
}
