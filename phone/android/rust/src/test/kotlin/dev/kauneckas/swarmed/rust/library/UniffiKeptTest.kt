package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.copiesOneByOne
import dev.kauneckas.swarmed.rust.generated.NoHandle
import dev.kauneckas.swarmed.rust.generated.PushException
import dev.kauneckas.swarmed.rust.generated.PushStanding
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
import dev.kauneckas.swarmed.rust.generated.PushRegistration as RustRegistration
import dev.kauneckas.swarmed.rust.generated.PushTried as RustPushTried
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

    @Test
    fun `each question about notices reaches the one in Rust that it is meant for`() =
        runBlocking {
            val rust = Pushes()
            val kept = UniffiKept(rust)
            assertEquals("Stands(on=true, registered=false)", kept.pushStanding().toString())
            assertEquals(PushDone.Done, kept.pushRegister(REGISTRATION))
            assertEquals(PushDone.Done, kept.pushEnd())
            assertEquals(PushTried.NotReached, kept.pushTry())
            assertEquals(listOf("stands", "registers $ADDRESS", "ends", "tries"), rust.asked)
        }

    @Test
    fun `each question about notices says why the host did not do it`() =
        runBlocking {
            val kept = UniffiKept(Pushes { throw PushException.TooOld() })
            assertEquals(PushFailed.TooOld, kept.pushStanding())
            assertEquals(PushFailed.TooOld, kept.pushRegister(REGISTRATION))
            assertEquals(PushFailed.TooOld, kept.pushEnd())
            assertEquals(PushFailed.TooOld, kept.pushTry())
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

    /** What Rust has of a link, for notices alone. */
    private class Pushes(
        private val first: () -> Unit = {},
    ) : RustKept(NoHandle) {
        val asked = mutableListOf<String>()

        override suspend fun pushStanding(): PushStanding {
            hears("stands")
            return PushStanding(on = true, key = "a key", registered = false)
        }

        override suspend fun pushRegister(to: RustRegistration) = hears("registers ${to.address}")

        override suspend fun pushEnd() = hears("ends")

        override suspend fun pushTry(): RustPushTried {
            hears("tries")
            return RustPushTried.NOT_REACHED
        }

        private fun hears(what: String) {
            first()
            asked += what
        }
    }

    private companion object {
        const val ADDRESS = "https://push.example/a-phone"
        val REGISTRATION = PushRegistration(ADDRESS, "signer", "key", "secret", emptySet())
        const val ASKS = 8
        const val COPYING = 5L
        val PRESS = Press("77887788778877887788778877887788", "9900990099009900")
    }
}
