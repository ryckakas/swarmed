package dev.kauneckas.swarmed.notices

import android.app.Notification
import android.app.PendingIntent
import android.content.Intent
import android.service.notification.StatusBarNotification
import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.lock.provesInTheDialog
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.passes
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** Where a pressed notice leads, in the whole app: nowhere at all before that is open. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
internal class PressedNoticeTest : ShowsHosts() {
    private val screen by lazy { StartsNotices(hosts) }
    private val shown get() = hosts.log.count { it == "show" }

    @Before
    fun `the Mac is shown, and both have notices`() {
        compose.runOnUiThread { screen.onScreen() }
        hosts.showing = { id -> hosts.shows(on(listOf(studio, mac).single { it.id == id })) }
        shows(studio)
        draws(studio, colour = "#201828")
        shows(mac)
        draws(mac, colour = "#ffffff")
    }

    /** What Android does as the user presses a notice of this [host]: it starts what that leads to. */
    private fun presses(
        session: Long?,
        host: HostId = studio.id,
    ): Intent = follows(NoticeTapped.leadsTo(compose.app, NoticeHost(host, "").hash, session))

    /** The same for one that is on the screen, which goes by that if it is made so. */
    private fun presses(notice: StatusBarNotification) {
        val goes = notice.notification.flags and Notification.FLAG_AUTO_CANCEL != 0
        if (goes) screen.android.cancel(notice.tag, notice.id)
        follows(notice.notification.contentIntent)
    }

    private fun follows(leads: PendingIntent): Intent {
        val opens = Robolectric.buildActivity(NoticeTapped::class.java, shadowOf(leads).savedIntent)
        val tapped = opens.create().get()
        assertTrue("it is gone before it is seen", tapped.isFinishing)
        compose.waitForIdle()
        return shadowOf(tapped).nextStartedActivity
    }

    private fun ScriptedView.opened(): List<Long> =
        told
            .map { (_, text) -> JSONObject(text) }
            .filter { it["type"] == "open" }
            .map { it.getLong("session") }

    private fun assertOpens(
        host: KnownHost,
        vararg sessions: Long,
    ) {
        compose.waitUntil { page(host).opened().size >= sessions.size }
        compose.waitForIdle()
        assertEquals(sessions.toList(), page(host).opened())
    }

    private fun isLocked() {
        compose.runOnUiThread { compose.app.lock.turnOn() }
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        compose.passes(6.minutes)
        assertFalse(compose.app.lock.inUse.value)
    }

    private fun comes() {
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }

    @Test
    fun `it opens the app's one screen as its icon does, and tells that nothing`() {
        val opens = presses(12)
        assertEquals(MainActivity::class.java.name, opens.component?.className)
        assertEquals(Intent.ACTION_MAIN, opens.action)
        assertEquals(setOf(Intent.CATEGORY_LAUNCHER), opens.categories)
        assertNull(opens.extras)
        assertNull(opens.data)
        val flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP
        assertEquals(flags or Intent.FLAG_ACTIVITY_SINGLE_TOP, opens.flags)
    }

    @Test
    fun `the session of another host is opened in that one's page, over the list too`() {
        opensList()
        presses(12)
        assertOpens(studio, 12)
        assertFalse(compose.app.pages.ownScreen.isOpen.value)
        assertOpens(mac)
        presses(12)
        assertOpens(studio, 12, 12)
    }

    @Test
    fun `while the app is locked nothing happens, and then the last one that was pressed`() {
        isLocked()
        presses(9, mac.id)
        presses(12)
        comes()
        assertEquals("nothing before the proof", 0, shown)
        assertEquals(emptyList<Long>(), page(studio).opened() + page(mac).opened())
        provesInTheDialog()
        compose.waitForIdle()
        assertOpens(studio, 12)
        assertEquals(1, shown)
        assertOpens(mac)
    }

    /** The user may turn back at the lock, and would else not know any more that something waits. */
    @Test
    fun `one that was pressed is there until its session is open`() {
        isLocked()
        with(screen) { runBlocking { shows().says(list(1, roses, hedge)) } }
        val all = screen.said()
        assertEquals(3, all.size)
        screen.android.activeNotifications.forEach(::presses)
        assertEquals("the app is locked", all, screen.said())
        presses(screen.android.activeNotifications.single { "Water the roses" in it.title() })
        comes()
        assertEquals("nobody has proven anything", all, screen.said())

        provesInTheDialog()
        compose.waitForIdle()
        assertOpens(studio, 12)
        assertEquals("the page has not said that it is open", all, screen.said())
        page(studio).says("""{"type":"waiting","sessions":[15]}""")
        compose.waitUntil {
            compose.waitForIdle()
            screen.said().none { it.startsWith("Water the roses") }
        }
        val left = screen.said().map { it.substringBefore(" | ") }
        assertEquals(listOf("1 session waits on Studio", "Trim the hedge"), left)
    }

    private fun StatusBarNotification.title() =
        notification.extras.getString(Notification.EXTRA_TITLE).orEmpty()

    @Test
    fun `a host that is gone by then opens nothing but the app`() {
        isLocked()
        presses(12)
        hosts.kept.value -= studio.id
        comes()
        provesInTheDialog()
        compose.waitForIdle()
        assertEquals(0, shown)
        presses(12, HostId(ByteArray(32) { 1 }))
        assertEquals(0, shown)
    }

    @Test
    fun `what is of no session leads to the host, and leaves its page as it is`() {
        opensList()
        presses(session = null)
        assertEquals(1, shown)
        assertFalse(compose.app.pages.ownScreen.isOpen.value)
        assertEquals(
            studio.id,
            compose.app.pages.alive.value.shown
                ?.id,
        )
        assertOpens(studio)
        assertOpens(mac)
    }

    /** As one whose key cannot be read, of which the app's own screens say so. */
    @Test
    fun `a host without a page leaves the app's own screen where it is`() {
        opensList()
        hosts.showing = {}
        presses(session = null)
        compose.passes(3.seconds)
        assertTrue(compose.app.pages.ownScreen.isOpen.value)
        shows(studio)
        assertTrue("the user went there themselves", compose.app.pages.ownScreen.isOpen.value)
    }

    @Test
    fun `it is done once, also when Android makes the screen anew`() {
        presses(12)
        assertOpens(studio, 12)
        compose.activityRule.scenario.recreate()
        compose.waitForIdle()
        comes()
        assertEquals(1, shown)
    }
}
