package dev.kauneckas.swarmed

import android.net.DnsResolver
import android.os.Looper
import android.system.ErrnoException
import android.system.OsConstants
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.Engine
import dev.kauneckas.swarmed.rust.generated.Family
import dev.kauneckas.swarmed.rust.generated.LookupException
import dev.kauneckas.swarmed.rust.generated.Trial
import dev.kauneckas.swarmed.rust.library.AndroidLookup
import dev.kauneckas.swarmed.rust.library.asksAndroid
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.net.InetAddress
import kotlin.time.Duration.Companion.seconds

/**
 * What only a real Android can show of the way between Kotlin and Rust. No test needs a host, nor
 * anything of the network but that there may be one.
 */
@RunWith(AndroidJUnit4::class)
class RustBorderTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp

    @Test
    fun a_panic_in_rust_is_a_failure_of_one_call_and_the_app_lives() =
        soon {
            val engine = Engine.start()
            repeat(2) {
                val broke = runCatching { engine.tries(Trial.PANICS) }.exceptionOrNull()
                val place = (broke as Broken.Broke).place
                assertTrue(place, place.matches(Regex("""\w+\.rs:\d+""")))
            }
            assertTrue(rust().newKey() is KeyRead.Key)
        }

    @Test
    fun a_call_that_is_cancelled_ends_in_rust() =
        soon {
            val engine = Engine.start()
            val call = launch { engine.tries(Trial.WAITS) }
            until { engine.openCalls() == 1u }
            call.cancelAndJoin()
            until { engine.openCalls() == 0u }
        }

    @Test
    fun a_link_tries_on_without_a_host_until_it_is_ended() =
        soon {
            val rust = rust()
            val key = (rust.newKey() as KeyRead.Key).key
            // Nothing listens on port 1. The ID is a public key that nobody has.
            val id = ByteArray(32) { if (it == 0) 0x58 else 0x66 }
            val nobody = rust.host(id, listOf("https://127.0.0.1:1/")) as HostRead.Found
            val phone = rust.phone(key, "0.1.0")
            val kept = phone.keep(nobody.host)

            val call = Request.call("anything", "{}".toByteArray())
            assertEquals(AskFailed.NotSent, kept.ask(call))
            val failed = kept.standing.first { it is Standing.Reaching && it.why != null }
            val why = (failed as Standing.Reaching).why
            assertTrue("$why", why is ReachFailed.NotReached)

            kept.end()
            assertEquals(listOf(Standing.Stopped), kept.standing.toList())
            phone.close()
        }

    /** RFC 6761 has every name server say of a name under `invalid` that there is none. */
    @Test
    fun android_lets_the_app_look_up_a_name_and_says_when_there_is_none() =
        soon {
            val wrong = CompletableDeferred<Throwable?>()
            val android = asksAndroid(app)
            val names =
                AndroidLookup { name, type, cancelled, answer ->
                    runCatching { android.ask(name, type, cancelled, Overhears(answer, wrong)) }
                        .onFailure(wrong::complete)
                        .getOrThrow()
                }
            val none = runCatching { names.addresses("relay.invalid", Family.V4) }
            assertTrue("$none", none.exceptionOrNull() is LookupException.NotFound)
            assertNull(wrong.await())
        }

    /**
     * Tells what is [wrong] with how Android answers, or null, and then hands on what it said: that
     * it did not let the app ask, or that it has the answer read on the thread that draws.
     */
    private class Overhears(
        private val answer: DnsResolver.Callback<List<InetAddress>>,
        private val wrong: CompletableDeferred<Throwable?>,
    ) : DnsResolver.Callback<List<InetAddress>> {
        override fun onAnswer(
            addresses: List<InetAddress>,
            rcode: Int,
        ) {
            wrong.complete(misread())
            answer.onAnswer(addresses, rcode)
        }

        override fun onError(error: DnsResolver.DnsException) {
            val why = error.cause as? ErrnoException
            wrong.complete(why?.takeIf { it.errno in NOT_LET } ?: misread())
            answer.onError(error)
        }

        private fun misread(): Throwable? =
            IllegalStateException("read on the thread that draws")
                .takeIf { Looper.getMainLooper().isCurrentThread }

        private companion object {
            val NOT_LET = setOf(OsConstants.EPERM, OsConstants.EACCES)
        }
    }

    private suspend fun rust(): Rust = (app.rust.filterNotNull().first() as Loaded.Ready).rust

    /** Longer than any wait of Rust's own, on an emulator that has just started and is slow. */
    private fun soon(test: suspend CoroutineScope.() -> Unit) =
        runBlocking { withTimeout(60.seconds, test) }

    private suspend fun until(holds: () -> Boolean) {
        while (!holds()) delay(5)
    }
}
