package dev.kauneckas.swarmed.notices

import android.app.Application
import android.app.NotificationManager.IMPORTANCE_DEFAULT
import android.app.NotificationManager.IMPORTANCE_HIGH
import android.app.NotificationManager.IMPORTANCE_NONE
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The kinds as Android's settings have them, and what the user chose there. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class NoticeChannelsTest : StartsNotices() {
    private fun turnsOff(vararg ids: String) =
        ids.forEach { android.getNotificationChannel(it).importance = IMPORTANCE_NONE }

    private fun turnsOn(id: String) {
        android.getNotificationChannel(id).importance = IMPORTANCE_HIGH
    }

    @Test
    fun `there are three for all hosts, and what is most pressing comes over all else`() {
        assertEquals(AndroidLets(showAny = true, off = emptySet()), Tray(context).lets())
        val all = android.notificationChannels.associate { it.name.toString() to it.importance }
        val expected =
            mapOf(
                "Needs you" to IMPORTANCE_HIGH,
                "Failed" to IMPORTANCE_HIGH,
                "Finished" to IMPORTANCE_DEFAULT,
            )
        assertEquals(expected, all)
    }

    @Test
    fun `a kind that the user turned off is off, and none is where the app may show nothing`() {
        val tray = Tray(context)
        turnsOff("finished")
        assertEquals(AndroidLets(showAny = true, off = setOf(WaitingKind.Finished)), tray.lets())
        val none = AndroidLets(showAny = false, off = WaitingKind.entries.toSet())
        turnsOff("needs-you", "failed")
        assertEquals("each by itself", none, tray.lets())
        turnsOn("needs-you")
        shadowOf(android).setNotificationsEnabled(false)
        assertEquals("the app as a whole", none, tray.lets())
    }

    /** Else the user would try, and nothing would come of it for a reason that nobody tells them. */
    @Test
    fun `what is of no kind goes by one that is on`() =
        runBlocking {
            val shows = shows()
            turnsOff("needs-you")
            shows.says(Pushed.Sample)
            assertEquals(listOf("failed"), onScreen().map { it.channelId })
            turnsOff("failed")
            shows.says(Pushed.Sample)
            assertEquals(listOf("finished"), onScreen().map { it.channelId })
        }
}
