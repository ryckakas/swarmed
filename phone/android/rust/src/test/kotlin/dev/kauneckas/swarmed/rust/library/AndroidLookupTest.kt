package dev.kauneckas.swarmed.rust.library

import android.net.DnsResolver
import android.os.CancellationSignal
import dev.kauneckas.swarmed.rust.generated.Family
import dev.kauneckas.swarmed.rust.generated.LookupException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter
import java.net.InetAddress
import java.util.concurrent.CyclicBarrier
import java.util.concurrent.Executors

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class AndroidLookupTest {
    private val android = Android()
    private val lookup = AndroidLookup(android)

    @Test
    fun `asks for the name and the type that Rust wants, and gives every address`() =
        runTest {
            val four = async { lookup.addresses(NAME, Family.V4) }
            runCurrent()
            assertEquals(NAME to DnsResolver.TYPE_A, android.asked)
            android.answer.onAnswer(listOf(address(192, 0, 2, 1), address(192, 0, 2, 2)), 0)
            assertEquals(
                listOf(listOf(192, 0, 2, 1), listOf(192, 0, 2, 2)),
                four.await().map { it.map(Byte::toUByte).map(UByte::toInt) },
            )

            val six = async { lookup.addresses(NAME, Family.V6) }
            runCurrent()
            assertEquals(NAME to DnsResolver.TYPE_AAAA, android.asked)
            val loopback = ByteArray(16).also { it[15] = 1 }
            android.answer.onAnswer(listOf(InetAddress.getByAddress(loopback)), 0)
            assertArrayEquals(loopback, six.await().single())
        }

    @Test
    fun `says that there is none, however Android fails`() {
        val failures =
            mapOf<String, (DnsResolver.Callback<List<InetAddress>>) -> Unit>(
                "no such name" to { it.onAnswer(emptyList(), 3) },
                "a code, and addresses" to { it.onAnswer(listOf(address(192, 0, 2, 1)), 2) },
                "no address" to { it.onAnswer(emptyList(), 0) },
                "an error" to { it.onError(error()) },
                "no permission" to { throw SecurityException("not for $NAME") },
            )
        for ((what, fails) in failures) {
            val failing = AndroidLookup { _, _, _, answer -> fails(answer) }
            runTest {
                val failure = runCatching { failing.addresses(NAME, Family.V4) }.exceptionOrNull()
                assertTrue("$what: $failure", failure is LookupException.NotFound)
                assertFalse(what, failure.toString().contains(NAME))
            }
        }
    }

    @Test
    fun `cancels Android's query when Rust gives up, and hears no answer after that`() =
        runTest {
            val given = async { lookup.addresses(NAME, Family.V4) }
            runCurrent()
            assertFalse(android.cancelled.isCanceled)
            given.cancel()
            runCurrent()
            assertTrue(android.cancelled.isCanceled)
            android.answer.onAnswer(listOf(address(192, 0, 2, 1)), 0)
            android.answer.onError(error())
            assertTrue(given.isCancelled)
        }

    @Test
    fun `goes on with the first answer alone`() =
        runTest {
            val given = async { runCatching { lookup.addresses(NAME, Family.V4) } }
            runCurrent()
            android.answer.onError(error())
            android.answer.onAnswer(listOf(address(192, 0, 2, 1)), 0)
            assertTrue(given.await().exceptionOrNull() is LookupException.NotFound)
        }

    @Test
    fun `takes an answer, an error and a cancel at the same moment`() {
        val threads = Executors.newFixedThreadPool(3).asCoroutineDispatcher()
        val answers = listOf(address(192, 0, 2, 1))
        val error = error()
        runBlocking {
            repeat(2_000) {
                val given =
                    launch(start = CoroutineStart.UNDISPATCHED) {
                        runCatching { lookup.addresses(NAME, Family.V4) }
                    }
                val together = CyclicBarrier(3)
                listOf<() -> Unit>(
                    { android.answer.onAnswer(answers, 0) },
                    { android.answer.onError(error) },
                    { given.cancel() },
                ).map { comes ->
                    async(threads) {
                        together.await()
                        comes()
                    }
                }.awaitAll()
                given.join()
            }
        }
        threads.close()
    }

    /** Stands in for Android, and answers when a test says so. */
    private class Android : Asks {
        lateinit var asked: Pair<String, Int>
        lateinit var cancelled: CancellationSignal
        lateinit var answer: DnsResolver.Callback<List<InetAddress>>

        override fun ask(
            name: String,
            type: Int,
            cancelled: CancellationSignal,
            answer: DnsResolver.Callback<List<InetAddress>>,
        ) {
            asked = name to type
            this.cancelled = cancelled
            this.answer = answer
        }
    }

    private companion object {
        const val NAME = "relay.example"

        fun address(vararg parts: Int): InetAddress =
            InetAddress.getByAddress(parts.map(Int::toByte).toByteArray())

        /** What Android makes when a query fails, which no app is to make on an older one. */
        fun error(): DnsResolver.DnsException =
            ReflectionHelpers.callConstructor(
                DnsResolver.DnsException::class.java,
                ClassParameter.from(Int::class.java, DnsResolver.ERROR_SYSTEM),
                ClassParameter.from(Throwable::class.java, null),
            )
    }
}
