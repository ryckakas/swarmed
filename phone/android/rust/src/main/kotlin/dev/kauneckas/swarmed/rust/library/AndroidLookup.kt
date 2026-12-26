package dev.kauneckas.swarmed.rust.library

import android.content.Context
import android.net.DnsResolver
import android.os.Build
import android.os.CancellationSignal
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.suspendCancellableCoroutine
import java.net.InetAddress
import kotlin.coroutines.resume

/**
 * How Android is asked for the addresses of a name: which of [DnsResolver]'s two types, and what
 * hears the answer. Apart from [AndroidLookup] so that a test can answer in Android's place.
 */
internal fun interface Asks {
    fun ask(
        name: String,
        type: Int,
        cancelled: CancellationSignal,
        answer: DnsResolver.Callback<List<InetAddress>>,
    )
}

/**
 * Looks up the names of relays, which iroh cannot do on Android by itself.
 *
 * Android does it, over the network that is the default one at that moment: so Private DNS and a VPN
 * count as the user set them, and no server is asked that Android would not ask.
 *
 * What went wrong is told without the name and without an address, since Rust hears of it.
 */
internal class AndroidLookup(
    private val android: Asks,
) {
    /** The addresses of [name] of one [type], or null if there are none to be had. */
    suspend fun addresses(
        name: String,
        type: Int,
    ): List<ByteArray>? =
        suspendCancellableCoroutine { waiting ->
            val cancelled = CancellationSignal()
            waiting.invokeOnCancellation { cancelled.cancel() }
            // Android can refuse right here, for one with a SecurityException.
            runCatching { android.ask(name, type, cancelled, Hears(waiting)) }
                .onFailure { waiting.goOn(null) }
        }
}

/** Hands what Android answers to the coroutine that waits for it. */
private class Hears(
    private val waiting: CancellableContinuation<List<ByteArray>?>,
) : DnsResolver.Callback<List<InetAddress>> {
    override fun onAnswer(
        answer: List<InetAddress>,
        rcode: Int,
    ) {
        val good = rcode == 0 && answer.isNotEmpty()
        waiting.goOn(if (good) answer.map(InetAddress::getAddress) else null)
    }

    override fun onError(error: DnsResolver.DnsException) = waiting.goOn(null)
}

/** Goes on with [value], unless it was cancelled or went on already. */
private fun <T> CancellableContinuation<T>.goOn(value: T) {
    if (isActive) resume(value)
}

/** Asks the Android that the app runs on. */
internal fun asksAndroid(context: Context): Asks {
    val resolver = resolver(context)
    return Asks { name, type, cancelled, answer ->
        val defaultNetwork = null
        val flags = DnsResolver.FLAG_EMPTY
        // Android's own thread will do: all that is done on it is to wake the coroutine.
        resolver.query(defaultNetwork, name, type, flags, Runnable::run, cancelled, answer)
    }
}

private fun resolver(context: Context): DnsResolver =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.CINNAMON_BUN) {
        val mainLooper = null
        DnsResolver(context, mainLooper)
    } else {
        olderResolver()
    }

/** The only way before Android 17, which brought the constructor and deprecated this. */
@Suppress("DEPRECATION")
private fun olderResolver(): DnsResolver = DnsResolver.getInstance()
