package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.copiesOneByOne
import dev.kauneckas.swarmed.rust.generated.NoHandle
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.concurrent.atomic.AtomicInteger
import kotlin.time.Duration.Companion.seconds
import dev.kauneckas.swarmed.rust.Request as AppRequest
import dev.kauneckas.swarmed.rust.generated.Answer as RustAnswer
import dev.kauneckas.swarmed.rust.generated.CameOf as RustCameOf
import dev.kauneckas.swarmed.rust.generated.Kept as RustKept
import dev.kauneckas.swarmed.rust.generated.Press as RustPress
import dev.kauneckas.swarmed.rust.generated.Request as RustRequest

/** How answers leave Rust, on the threads that the app really has. */
class UniffiKeptTest {
    @Test
    fun `all wait for the host together, and each answer is counted before the next is copied`() =
        onThreads {
            val rust = HandsOver()
            val kept = UniffiKept(rust)
            withTimeout(30.seconds) {
                val asks =
                    List(ASKS) { number ->
                        async {
                            withContext(copiesOneByOne) {
                                if (number % 2 == 0) {
                                    kept.ask(AppRequest.listing())
                                } else {
                                    kept.cameOf(PRESS)
                                }
                                rust.uncounted.decrementAndGet()
                            }
                        }
                    }
                while (rust.waiting.get() < ASKS) delay(1)
                rust.goesOn.complete(Unit)
                asks.awaitAll()
            }
            assertEquals(1, rust.most.get())
        }

    private fun onThreads(
        threads: CoroutineDispatcher = Dispatchers.Default,
        does: suspend CoroutineScope.() -> Unit,
    ) = runBlocking(threads, does)

    /** What Rust has of a link, without Rust. All that is asked of it is answered at once. */
    private class HandsOver : RustKept(NoHandle) {
        val goesOn = CompletableDeferred<Unit>()
        val waiting = AtomicInteger()
        val uncounted = AtomicInteger()
        val most = AtomicInteger()

        override suspend fun ask(
            request: RustRequest,
            press: RustPress?,
            atMost: ULong?,
        ): RustAnswer = copied()

        override suspend fun cameOf(press: RustPress) = RustCameOf.Done(copied())

        private suspend fun copied(): RustAnswer {
            waiting.incrementAndGet()
            goesOn.await()
            return copies()
        }

        /** Takes long enough for another one to come in between, if it could. */
        private fun copies(): RustAnswer {
            most.accumulateAndGet(uncounted.incrementAndGet(), ::maxOf)
            Thread.sleep(COPYING)
            return RustAnswer(200u, emptyMap(), ByteArray(0))
        }
    }

    private companion object {
        const val ASKS = 8
        const val COPYING = 5L
        val PRESS = Press("77887788778877887788778877887788", "9900990099009900")
    }
}
