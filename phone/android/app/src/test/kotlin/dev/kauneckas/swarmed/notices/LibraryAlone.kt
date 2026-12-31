package dev.kauneckas.swarmed.notices

import android.content.BroadcastReceiver
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.SharedPreferences
import android.os.Bundle
import dev.kauneckas.swarmed.hosts.StandInKeystore
import org.junit.rules.ExternalResource
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.util.ReflectionHelpers
import org.unifiedpush.android.connector.keys.DefaultKeyManager
import java.util.Collections

/** As long as the library takes for a key of a host. */
internal val A_REAL_KEY = "B" + "a".repeat(86)
internal val ANOTHER_REAL_KEY = "B" + "c".repeat(86)

/**
 * The push library itself, with its files and a Keystore. **What it would have the part of it do that asks
 * Google is caught in [sent],** so that nothing of it leaves the test.
 *
 * As a push comes in, the library also acts by itself, past [sent]. So that part of it is taken from the
 * test's phone, which has it from the app's manifest.
 */
internal class LibraryAlone : ExternalResource() {
    val sent: MutableList<Intent> = Collections.synchronizedList(mutableListOf())

    /** What becomes of it right before that. */
    var sends: () -> Unit = {}
    val keystore = StandInKeystore()
    val library by lazy { UnifiedPushLibrary(phone) }

    /** What it keeps for the part that asks Google. */
    val kept: SharedPreferences
        get() = phone.getSharedPreferences("UP-embedded_fcm", Context.MODE_PRIVATE)

    private val phone by lazy {
        object : ContextWrapper(RuntimeEnvironment.getApplication()) {
            override fun getApplicationContext(): Context = this

            override fun sendBroadcast(intent: Intent) {
                sends()
                sent += intent
            }

            override fun sendBroadcast(
                intent: Intent,
                receiverPermission: String?,
                options: Bundle?,
            ) = sendBroadcast(intent)
        }
    }

    /** What it knows a registration by, once it has asked for one for [instance]. */
    fun registers(instance: Instance): String {
        check(library.register(instance)) { "it did not ask" }
        return checkNotNull(sent.last().getStringExtra("token"))
    }

    /** The two keys that a host encrypts by. */
    fun keysOf(instance: Instance): Pair<String, String> {
        val keys = checkNotNull(DefaultKeyManager(phone).getPublicKeySet(instance.name))
        return keys.pubKey to keys.auth
    }

    override fun before() {
        forgets()
        val app = RuntimeEnvironment.getApplication()
        asksGoogle().forEach(app::unregisterReceiver)
    }

    override fun after() = forgets()

    /** What would, on this phone. */
    fun asksGoogle(): List<BroadcastReceiver> =
        shadowOf(RuntimeEnvironment.getApplication())
            .registeredReceivers
            .map { it.broadcastReceiver }
            .filter { it.javaClass.name.startsWith("org.unifiedpush.") }

    /** It has its database open for as long as the process lives, and each test has another phone. */
    private fun forgets() {
        val store = Class.forName("org.unifiedpush.android.connector.internal.DBStore")
        ReflectionHelpers.setStaticField(store, "instance", null)
    }
}
