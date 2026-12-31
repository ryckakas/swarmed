package dev.kauneckas.swarmed.notices

import android.app.Notification
import android.app.NotificationManager
import android.os.Build
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.HostsOfATest
import dev.kauneckas.swarmed.hosts.NOBODY
import dev.kauneckas.swarmed.hosts.loadedRust
import dev.kauneckas.swarmed.hosts.soon
import dev.kauneckas.swarmed.page.mark
import dev.kauneckas.swarmed.page.onMain
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * What a decrypted push has a real Android show, and where a press on that leads. The app itself is paired
 * with nobody for this, so a press opens it and no more.
 */
@RunWith(AndroidJUnit4::class)
class NoticesOnAndroidTest {
    private val test = InstrumentationRegistry.getInstrumentation()
    private val app = test.targetContext.applicationContext as SwarmedApp
    private val android = app.getSystemService(NotificationManager::class.java)
    private val own = HostsOfATest(app)
    private val instance = Instance(mark(), "the key of nobody")

    /** The test build keeps the permission: to take it back Android would end the app, and the tests. */
    @Before
    fun setUp() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val asked = "android.permission.POST_NOTIFICATIONS"
            test.uiAutomation.grantRuntimePermission(app.packageName, asked)
        }
        until("the app has started") { (app.pushes as PushesToNobody).log.isNotEmpty() }
        // Right after that it takes away the notices of all hosts but its own, and tells nobody.
        SystemClock.sleep(1_000)
    }

    @After
    fun tearDown() {
        onScreen().forEach { android.cancel(it.tag, it.id) }
        own.end()
    }

    @Test
    fun a_push_is_shown_and_names_nothing_on_a_locked_phone_and_goes_with_the_next() =
        soon {
            val hears = hears()
            hears.message(instance.name, recorded("needs-you"))
            until("it is shown") { onScreen().size == 1 }
            val shown = onScreen().single().notification
            assertEquals("Water the roses", shown.title())
            assertEquals("needs-you", shown.channelId)
            assertEquals(Notification.VISIBILITY_PRIVATE, shown.visibility)
            assertEquals("A session needs you", shown.publicVersion.title())
            hears.message(instance.name, recorded("nothing-waits"))
            until("it is gone") { onScreen().isEmpty() }
        }

    @Test
    fun a_pressed_notice_opens_the_app_and_tells_it_the_session() =
        soon {
            hears().message(instance.name, recorded("needs-you"))
            until("it is shown") { onScreen().size == 1 }
            val opens = test.addMonitor(MainActivity::class.java.name, null, false)
            onScreen()
                .single()
                .notification.contentIntent
                .send()
            val opened = opens.waitForActivityWithTimeout(LONGEST)
            test.removeMonitor(opens)
            assertNotNull("the app opens", opened)
            onMain { opened.finish() }
            assertEquals(12L, app.pressed.value?.session)
            assertEquals(NOBODY.hashed(), app.pressed.value?.host)
        }

    /** What the app does with what it decrypted, for a host whose notices are on. */
    private suspend fun hears(beside: CoroutineDispatcher = Dispatchers.IO): HearsPushes {
        val rust = app.loadedRust()
        val hosts = own.paired(rust, "Studio")
        val place = Place(instance, hostHas = HostHas.Yes)
        val disk = hosts.notices.all().getValue(NOBODY)
        check(disk.change { KeptNotices(isOn = true, place = place) }) { "it is not kept" }
        val shows = ShowsNotices(hosts, Tray(app), { null }, { 1 }, beside)
        val addresses = LibraryAddresses({ app.pushes }, beside)
        return HearsPushes(hosts.notices, addresses, rust::pushed, shows, beside)
    }

    private fun onScreen() =
        android.activeNotifications.filter { it.tag.orEmpty().startsWith(NOBODY.hashed()) }

    private fun Notification?.title(): String? =
        this?.extras?.getCharSequence(Notification.EXTRA_TITLE)?.toString()

    private companion object {
        /** For an emulator that has just started, which is slow. */
        const val LONGEST = 30_000L
    }
}
