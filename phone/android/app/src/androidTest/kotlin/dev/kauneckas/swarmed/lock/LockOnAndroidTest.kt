package dev.kauneckas.swarmed.lock

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.view.View
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.inspector.WindowInspector
import android.webkit.WebView
import androidx.core.view.allViews
import androidx.lifecycle.Lifecycle.State
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.CodeOfNobody
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.loadedRust
import dev.kauneckas.swarmed.page.onMain
import dev.kauneckas.swarmed.page.tell
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import javax.crypto.KeyGenerator
import kotlin.time.Duration.Companion.seconds

/**
 * The lock with a real screen lock, a real Keystore and Android's own dialog: what opens the app, and
 * that nothing of it is there before that.
 *
 * - **It sets a PIN,** so it runs only on an emulator that has no screen lock. Elsewhere it says that this
 *   was not checked. [tearDown] takes the PIN away again, and phone/device-test.sh does where a run
 *   breaks off.
 * - **Each test needs an app that was never open in its process.** One that was would stay open for five
 *   minutes, whatever the key says. So phone/device-test.sh runs each by itself, and says so to it. Then
 *   it fails where it would else say that it was not checked.
 * - **Nobody waits those five minutes here.** A key of the test's own is in the place of the app's, for
 *   which a proof counts a few seconds. Android's Keystore says the same of either once that is over.
 */
@RunWith(AndroidJUnit4::class)
class LockOnAndroidTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val phone = PhoneWithPin()
    private val hosts = File(app.noBackupFilesDir, "hosts")
    private var isSet = false
    private var screen: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        val why = phone.whyNone() ?: notInThisRun()
        if (why != null) {
            tell("NOT CHECKED here: the lock with a PIN, as $why")
            return
        }
        isSet = true
        phone.setsPin()
        pairs()
        turns(isOn = true)
    }

    /** The app goes by it from then on, and its file is as it was. */
    private fun turns(isOn: Boolean) =
        app.switchFile.staysAsItWas {
            onMain { app.lock.switch.turns(isOn) }
            until("the lock is on: $isOn") { onMain { app.lock.switch.isOn } == isOn }
        }

    private fun notInThisRun(): String? {
        val why =
            when {
                onMain { app.lock.stands.value } != LockStands.Looking -> "the app was open before"
                hosts.list().orEmpty().isNotEmpty() -> "the app is paired with somebody's host"
                else -> return null
            }
        val isByItself = InstrumentationRegistry.getArguments().getString("by_itself") == "true"
        check(!isByItself) { why }
        return why
    }

    private fun pairs() =
        runBlocking {
            withTimeout(60.seconds) {
                val running = app.running.filterNotNull().first()
                val code = CodeOfNobody(app.loadedRust())
                val attempt = (running.hosts.ready(code) as Ready.Go).attempt
                attempt.numberCame(HOST)
                assertTrue(attempt.paired() is Saved.Yes)
            }
        }

    /** The PIN first of all, whatever else goes wrong: with it every later test would wait for ever. */
    @After
    fun tearDown() {
        if (!isSet) return
        try {
            phone.losesPin()
        } finally {
            screen?.close()
            turns(isOn = false)
            keys().deleteEntry(UnlockKey.ALIAS)
            hosts.listFiles().orEmpty().forEach(File::delete)
        }
    }

    @Test
    fun without_a_recent_unlock_the_app_is_closed_until_the_pin_in_android_s_dialog() {
        if (!isSet) return
        putsKey(counts = 1)
        until("no unlock counts any more") { UnlockKey().looks() == KeySays.NotProven }
        opensApp()
        until("the app asks") { onMain { app.lock.stands.value } is LockStands.Asking }
        // Of what lies below the dialog Android tells nobody anything, so nothing could be found there.
        val dialog = app.getString(R.string.lock_ask_unlock)
        phone.closesDialog(dialog)
        untilItSays(app.getString(R.string.lock_heading))
        assertNothingIsThere()
        phone.presses(app.getString(R.string.lock_unlock))
        phone.typesPinInto(dialog)
        assertOpens()
    }

    @Test
    fun the_phone_s_unlock_opens_the_app_by_its_key_and_nobody_is_asked() {
        if (!isSet) return
        // To set the PIN may count as an unlock. That is over by then, so that only the next one is left.
        putsKey(counts = 20)
        until("no unlock counts any more") { UnlockKey().looks() == KeySays.NotProven }
        phone.isUnlocked()
        val seen = LockSeen(app.lock)
        opensApp()
        val again = comesUntilItOpens(seen)
        tell("The lock went by the phone's key, after it looked again $again times: $seen")
        assertOpens()
        assertEquals("how often it asked, which went through $seen", again, seen.asked)

        // The app's own key, made as the app makes it, for which the same unlock counts longer.
        keys().deleteEntry(UnlockKey.ALIAS)
        assertEquals(KeySays.MadeAnew, UnlockKey().looks())
        assertEquals(KeySays.Usable, UnlockKey().looks())
    }

    /**
     * How often the app came again before it opened, with nobody who proves anything.
     *
     * An emulator can be so slow that the app is busy with its first picture for longer than the lock
     * waits. Then the lock asks the user, as it should, though the key would say that the phone was just
     * unlocked. That alone is no fault: the app leaves the screen and comes back, and the lock looks
     * anew. Whatever else has it ask is one, and fails at once.
     */
    private fun comesUntilItOpens(seen: LockSeen): Int {
        var again = 0
        while (!seen.opens()) {
            if (!seen.gaveUpTheKey() || again == MOST) fail("it asked, and went through: $seen")
            again++
            phone.closesDialog(app.getString(R.string.lock_ask_unlock))
            checkNotNull(screen).moveToState(State.CREATED).moveToState(State.RESUMED)
        }
        return again
    }

    private fun opensApp() {
        screen = ActivityScenario.launch(MainActivity::class.java)
    }

    private fun assertNothingIsThere() {
        assertEquals("said of a host", emptyList<String>(), phone.words().filter { HOST in it })
        assertEquals("the app's own and the lock's", 2, windows().size)
        onMain {
            for (window in windows()) {
                assertTrue("no page", window.allViews.none { it is WebView })
                val flags = (window.layoutParams as LayoutParams).flags
                assertEquals("secure", FLAG_SECURE, flags and FLAG_SECURE)
            }
        }
        checkNotNull(screen).onActivity {
            val all = it.findViewById<View>(android.R.id.content)
            assertEquals("its own window", View.INVISIBLE, all.visibility)
        }
    }

    /** That the host is named then shows also that a look before that would have found it. */
    private fun assertOpens() {
        until("the app is open") { onMain { app.lock.stands.value } == LockStands.Open }
        untilItSays(HOST)
        until("the lock's window is gone") { windows().size == 1 }
    }

    /** All that the app has open. */
    private fun windows(): List<View> = WindowInspector.getGlobalWindowViews()

    /** One like the app's own, but that a proof [counts] only so many seconds for it. */
    private fun putsKey(counts: Int) {
        val spec =
            KeyGenParameterSpec
                .Builder(UnlockKey.ALIAS, KeyProperties.PURPOSE_ENCRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setUserAuthenticationRequired(true)
                .countsFor(counts)
                .build()
        val generator = KeyGenerator.getInstance("AES", AndroidKeySafe.STORE)
        generator.init(spec)
        generator.generateKey()
    }

    /** The one way that every Android has. It means the PIN and a strong biometric, as the app's does. */
    @Suppress("DEPRECATION")
    private fun KeyGenParameterSpec.Builder.countsFor(seconds: Int) =
        setUserAuthenticationValidityDurationSeconds(seconds)

    private fun keys() = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }

    private fun untilItSays(words: String) =
        until("it says $words") { phone.words().any { words in it } }

    private companion object {
        const val HOST = "Somebody's Mac"

        /** So often it may come again. */
        const val MOST = 3
    }
}
