package dev.kauneckas.swarmed.notices

import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.util.Log
import dev.kauneckas.swarmed.SwarmedApp
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.MessagingReceiver
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import kotlin.time.Duration.Companion.seconds

/**
 * Where the push library brings what it has for the app: pushes, and what became of an address.
 *
 * **All of it is done before the broadcast is over,** the notice on the screen among it. As long as one
 * runs, Android neither freezes nor ends the app, and the library keeps the phone awake for ten seconds.
 *
 * **It is no `PushService`, and is not to become one,** though the library would rather have that and calls
 * this class deprecated. The library ends its own broadcast before such a service has the push. To Android
 * an app that is bound to its own service has nothing to do, and may be frozen or ended from then on: a
 * phone that lies there locked could show the notice minutes later, or never. A version of the library
 * without [MessagingReceiver] breaks the build, as it should: somebody has to find another way first.
 *
 * It ends by itself after [LONGEST] too. What was not begun by then is lost, and the next push has all
 * that waits. One comes after the other, on a thread of its own: the library reads the disk and decrypts.
 * The time counts from when a broadcast comes and not from its turn, since Android waits for all of them.
 */
class PushReceiver : MessagingReceiver() {
    /** Whether what this one brings is about an instance that the library still had. */
    private var isOfOneKept = false

    /** When the time of this one is up, by [SystemClock.uptimeMillis]. */
    private var end = 0L

    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        val pending = goAsync()
        val latest = SystemClock.uptimeMillis() + LONGEST.inWholeMilliseconds
        ONE.submit {
            isOfOneKept = false
            end = latest
            // As the library does it: what breaks in there ends the broadcast, and not the app.
            runCatching {
                super.onReceive(context, intent)
                isOver(context, intent)
            }.onFailure(::broke)
            pending.finish()
        }
    }

    override fun onMessage(
        context: Context,
        message: PushMessage,
        instance: String,
    ) = hears(context) {
        if (message.decrypted) message(instance, message.content) else unread(instance)
    }

    override fun onNewEndpoint(
        context: Context,
        endpoint: PushEndpoint,
        instance: String,
    ) = hears(context) {
        val keys = endpoint.pubKeySet
        val address = keys?.let { PushAddress(endpoint.url, it.pubKey, it.auth) }
        address(instance, address)
    }

    override fun onRegistrationFailed(
        context: Context,
        reason: FailedReason,
        instance: String,
    ) = hears(context) {
        val needsUser = reason == FailedReason.ACTION_REQUIRED
        failed(instance, if (needsUser) AddressGot.NoPlayServices else AddressGot.NotReached)
    }

    override fun onUnregistered(
        context: Context,
        instance: String,
    ) {
        isOfOneKept = true
        hears(context) { address(instance, null) }
    }

    /**
     * Google has heard of the end once this comes for an instance that the library has no more. If it has
     * one still, it lets go of it just now and tells Google, and then the same comes again.
     */
    private fun isOver(
        context: Context,
        intent: Intent,
    ) {
        val token = intent.getStringExtra(TOKEN)
        val isEnd = intent.action == UNREGISTERED && !isOfOneKept
        if (isEnd && token != null) context.swarmed().pushes.isOver(token)
    }

    private fun hears(
        context: Context,
        what: suspend HearsPushes.() -> Unit,
    ) {
        val app = context.swarmed()
        runBlocking {
            withTimeoutOrNull(end - SystemClock.uptimeMillis()) {
                app.rust.first { it != null }
                app.running.value
                    ?.notices
                    ?.hears
                    ?.does(what)
            }
        }
    }

    /** Else a notice that never came would leave no trace. What it says itself may name a secret. */
    private fun broke(why: Throwable) {
        Log.w("Swarmed", "What the push library brought was not done: ${why.javaClass.simpleName}")
    }

    private fun Context.swarmed() = applicationContext as SwarmedApp

    private companion object {
        /** Less than the ten seconds for which the library keeps the phone awake. */
        val LONGEST = 8.seconds
        val ONE: ExecutorService = Executors.newSingleThreadExecutor()

        /** By the names of UnifiedPush, which the library has for itself. */
        const val UNREGISTERED = "org.unifiedpush.android.connector.UNREGISTERED"
        const val TOKEN = "token"
    }
}
