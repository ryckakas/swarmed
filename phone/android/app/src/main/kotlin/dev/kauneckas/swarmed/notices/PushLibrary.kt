package dev.kauneckas.swarmed.notices

import android.content.Context
import android.util.Log
import androidx.core.content.edit
import org.unifiedpush.android.connector.UnifiedPush
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * The library that gets the phone's addresses from Google. It is asked here, and what comes of that it
 * says to [PushReceiver], with no link between the two but the name of an [Instance].
 *
 * It writes and reads the disk, so nobody asks it on the main thread. It is an interface so that no test
 * ever reaches Google.
 */
interface PushLibrary {
    /** Asks for an address for [instance], and says whether it could. It is no error to ask again. */
    fun register(instance: Instance): Boolean

    /** Ends the one of this [name], here and at Google. It is no error if there is none. */
    fun unregister(name: String)

    /** Google has heard that the registration is over that the library itself knows as [token]. */
    fun isOver(token: String)

    /** Has it keep nothing of any registration but of those for one of these [signers]. */
    fun keepsOnly(signers: Set<String>)
}

/**
 * [UnifiedPush], with the part of it that stands in for another app and is in this one.
 *
 * - **It asks with the host's own key each time.** Google then takes pushes for the address from that host
 *   alone. Without a key the library would have them go through a server of somebody else's.
 * - **The part that asks Google keeps the host's key** under the registration's token, and never deletes
 *   it. So that is done here, once Google has heard: it reads the key to say what is over.
 * - **One call at a time.** As the last registration ends, the library forgets which app gives out the
 *   addresses. One that begins at that moment would then be asked for nowhere, and nobody would say so.
 */
class UnifiedPushLibrary(
    private val context: Context,
) : PushLibrary {
    private val one = ReentrantLock()

    override fun register(instance: Instance): Boolean =
        does {
            UnifiedPush.saveDistributor(context, context.packageName)
            UnifiedPush.register(context, instance.name, null, instance.signer)
        }

    override fun unregister(name: String) {
        does { UnifiedPush.unregister(context, name) }
    }

    override fun isOver(token: String) {
        does { keys().edit { remove(KEY_OF + token) } }
    }

    override fun keepsOnly(signers: Set<String>) {
        does {
            val all = keys().all.filterKeys { it.startsWith(KEY_OF) }
            val over = all.filterValues { it !in signers }.keys
            if (over.isNotEmpty()) keys().edit { over.forEach(::remove) }
        }
    }

    private fun keys() = context.getSharedPreferences(KEPT, Context.MODE_PRIVATE)

    /**
     * Whether it did it. It keeps its registrations in a database and its keys in the Keystore, and what
     * those throw is not all known. Nothing of it may end the app, which would ask again over each link.
     */
    private fun does(what: () -> Unit): Boolean =
        one
            .withLock { runCatching(what) }
            .onFailure {
                Log.w("Swarmed", "The push library did not do it: ${it.javaClass.simpleName}")
            }.isSuccess

    private companion object {
        /** By the names that the library has for them (`Constants.kt` of its embedded distributor). */
        const val KEPT = "UP-embedded_fcm"
        const val KEY_OF = "$KEPT:vapid:"
    }
}
