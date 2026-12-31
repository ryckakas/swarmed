package dev.kauneckas.swarmed.notices

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.CodeOfNobody
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.NOBODY
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.loadedRust
import dev.kauneckas.swarmed.hosts.soon
import dev.kauneckas.swarmed.page.Draft
import dev.kauneckas.swarmed.page.DraftsFile
import dev.kauneckas.swarmed.page.PageFiles
import dev.kauneckas.swarmed.page.onMain
import dev.kauneckas.swarmed.page.tell
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import kotlin.time.Duration.Companion.minutes

/**
 * Leaves a notice on the phone for somebody who wants to see one: locked, or as it is pressed. **It does
 * nothing unless the run names a recorded push** that has something to show, by what its file is called
 * after `host-push-`:
 *
 * ```sh
 * adb -s <serial> shell am instrument -w -e stays needs-you \
 *     -e class dev.kauneckas.swarmed.notices.NoticesToLookAtTest \
 *     dev.kauneckas.swarmed.dev.test/androidx.test.runner.AndroidJUnitRunner
 * ```
 *
 * With `-e later not-paired` too, Android brings the app that push one to two minutes after the run. **By
 * then the app has ended,** as it has for most pushes, and Android starts it for this one. The host has a
 * text by then that was not sent, and a profile in WebView, to see what becomes of them.
 *
 * - **It goes the whole way,** from Android's broadcast through the library and the app's own files. So the
 *   test build itself is paired with [NOBODY] after it, and has what a backup must not take. Remove it
 *   before the other tests run.
 * - **The notice outlives the run,** which ends the app but does not stop it for good. Whoever presses it
 *   then opens the app as it is, with the real push library.
 * - **That library asks Google for nothing,** as the part of it that would is switched off here for as long
 *   as the test build is installed. Else the app would have Google told that a registration is over.
 */
@RunWith(AndroidJUnit4::class)
class NoticesToLookAtTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val library = LibraryKnows(app)

    /** For a key that nobody has. It has the form of one, or the app could not tell a host of an address. */
    private val instance = Instance("to look at", "B" + "A".repeat(86))

    @Test
    fun what_a_recorded_push_shows_stays_there() {
        val stays = argument("stays")
        if (stays == null) {
            tell("NOT DONE here: a notice that stays, since the run names no push for it")
            return
        }
        asksGoogleForNothing()
        val notices = NoticesOfNobody(app)
        notices.mayCome()
        soon {
            val hosts = pairs()
            val token = library.knows(instance)
            val keys = library.keysOf(instance)
            val address = PushAddress("https://push.example/nobody", keys.pubKey, keys.auth)
            val place = Place(instance, address, HostHas.Yes, emptySet())
            val disk = hosts.notices.all().getValue(NOBODY)
            // As new, so that any push may come after any other.
            check(disk.change { KeptNotices(isOn = true, place = place) }) { "it is not kept" }
            notices.allGo()

            fun push(name: String) =
                app.pushFor(token, encryptedAsAHost(recorded(name), keys.pubKey, keys.auth))
            app.sendBroadcast(push(stays))
            until("$stays is shown") { notices.onScreen().isNotEmpty() }
            argument("later")?.let { later ->
                hadAPage(hosts.all.value.single())
                comesLater(push(later))
            }
        }
    }

    private fun argument(name: String) = InstrumentationRegistry.getArguments().getString(name)

    /** The app itself, which nobody else may be paired with. */
    private suspend fun pairs(): Hosts {
        val hosts =
            app.running
                .filterNotNull()
                .first()
                .hosts
        val attempt = (hosts.ready(CodeOfNobody(app.loadedRust())) as Ready.Go).attempt
        check(hosts.all.value.all { it.id == NOBODY }) { "the app is paired with somebody's host" }
        attempt.numberCame("Studio")
        check(attempt.paired() is Saved.Yes) { "the phone is not paired" }
        return hosts
    }

    /** By Android, which keeps to it in every later process of the app. */
    private fun asksGoogleForNothing() {
        // Android leaves out what the run before this one has switched off, unless it is asked for that.
        val which = PackageManager.GET_RECEIVERS or PackageManager.MATCH_DISABLED_COMPONENTS
        val all = app.packageManager.getPackageInfo(app.packageName, which)
        val asks = all.receivers.orEmpty().filter { it.name.startsWith(ASKS_GOOGLE) }
        check(asks.isNotEmpty()) { "the part that asks Google has another name" }
        for (each in asks) {
            app.packageManager.setComponentEnabledSetting(
                ComponentName(app, each.name),
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                PackageManager.DONT_KILL_APP,
            )
        }
    }

    /** What a page of this [host] would have left on the phone. */
    private fun hadAPage(host: KnownHost) {
        val folder = File(app.noBackupFilesDir, "pages/${PageFiles.nameOf(host.id)}")
        val safe = AndroidKeySafe(AndroidKeySafe.Key.Drafts)
        val drafts = DraftsFile(folder, host.id, host.profile, safe)
        val text = Draft("1/message", "Water the roses", changedAt = System.currentTimeMillis())
        folder.mkdirs()
        check(drafts.put(listOf(text))) { "the text is not kept" }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            onMain { ProfileStore.getInstance().getOrCreateProfile(host.profile) }
            // WebView writes its names down some ten seconds later, and this run ends the app. In the next
            // process it would know no such profile: there would be none to delete, and what is in its
            // folder would stay, for the next profile that is made to find.
            val names = File(app.dataDir, "app_webview/pref_store")
            until("WebView has written the profile's name down") {
                names.exists() && host.profile in names.readText()
            }
        } else {
            error("this WebView has no profiles")
        }
    }

    /** Android keeps an alarm, and what it brings, when the app ends. */
    private fun comesLater(push: Intent) {
        val flags = PendingIntent.FLAG_ONE_SHOT or PendingIntent.FLAG_IMMUTABLE
        // Also on a phone that sleeps, as a push does.
        app.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(
            AlarmManager.ELAPSED_REALTIME_WAKEUP,
            SystemClock.elapsedRealtime() + 1.minutes.inWholeMilliseconds,
            PendingIntent.getBroadcast(app, 0, push, flags),
        )
    }

    private companion object {
        /** The receivers of the library's part that stands in for another app. */
        const val ASKS_GOOGLE = "org.unifiedpush.android.embedded_fcm_distributor."
    }
}
