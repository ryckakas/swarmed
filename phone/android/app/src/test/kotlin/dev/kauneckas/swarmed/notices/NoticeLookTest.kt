package dev.kauneckas.swarmed.notices

import android.app.Application
import android.app.Notification
import android.app.PendingIntent
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** What stands in a notice, on the unlocked phone and on the locked one. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class NoticeLookTest : StartsNotices() {
    private fun Notification.alone(): String = checkNotNull(publicVersion).said()

    private fun shown(
        said: Pushed,
        does: (List<Notification>) -> Unit,
    ) = runBlocking {
        shows().says(said)
        does(onScreen())
    }

    @Test
    fun `a session's notice says what waits, why and where`() =
        shown(list(1, roses, hedge, fence)) { all ->
            val expected =
                listOf(
                    "3 sessions wait on Studio | Studio",
                    "Water the roses | Needs you, garden / water | Studio",
                    "Trim the hedge | Stopped with an error, garden / trim | Studio",
                    "Paint the fence | Finished, paint | Studio",
                )
            assertEquals(expected, all.map { it.said() })
            val channels = listOf("needs-you", "needs-you", "failed", "finished")
            assertEquals(channels, all.map { it.channelId })
            val since = listOf(1_012_000L, 1_015_000L, 1_009_000L)
            assertEquals(since, all.drop(1).map { it.`when` })
        }

    @Test
    fun `both sides of it say since when it waits`() =
        shown(list(1, roses)) { all ->
            val sides = listOf(all.single(), checkNotNull(all.single().publicVersion))
            assertEquals(listOf(1_012_000L, 1_012_000L), sides.map { it.`when` })
            assertTrue(sides.all { it.extras.getBoolean(Notification.EXTRA_SHOW_WHEN) })
        }

    /** The rest goes as the session is open or waits no more, whether it was pressed or not. */
    @Test
    fun `only what is of no session goes as it is pressed`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, hedge))
            shows.says(Pushed.Sample, mac)
            shows.says(Pushed.SomethingWaits, mac)

            fun goes(host: KnownHost) =
                onScreen(host).map { it.flags and Notification.FLAG_AUTO_CANCEL != 0 }
            assertEquals(listOf(false, false, false), goes(studio))
            assertEquals(listOf(true, true), goes(mac))
        }

    /** The most that a locked phone shows, if the user has Android hide there what is private. */
    @Test
    fun `its other side has no name in it, of a session, a repository, a task or a host`() =
        runBlocking {
            val shows = shows()
            shows.says(list(1, roses, hedge, fence, more = 2))
            shows.says(Pushed.SomethingWaits, mac)
            shows.says(Pushed.Sample, mac)
            val expected =
                setOf(
                    "Sessions wait for you",
                    "A session needs you",
                    "A session failed",
                    "A session finished",
                    "Something waits for you",
                    "Notices reach this phone.",
                )
            assertEquals(expected, onScreen().map { it.alone() }.toSet())
            val names = listOf("Studio", "Mac", "garden", "water", "roses", "hedge", "fence")
            for (notice in onScreen()) {
                assertEquals(Notification.VISIBILITY_PRIVATE, notice.visibility)
                val other = checkNotNull(notice.publicVersion)
                val all = "$other ${other.extras}"
                assertTrue(all, other.said() in all)
                for (name in names) assertFalse(name, name in all)
                assertNull(other.contentIntent)
            }
        }

    @Test
    fun `nothing in one can be pressed but the notice itself, which leads into the app`() =
        runBlocking {
            val address =
                waiting(
                    7,
                    WaitingKind.NeedsYou,
                    "https://a.example",
                    "+49 30 1234" to "a@b.example",
                )
            val shows = shows()
            shows.says(list(1, address, roses))
            shows.says(Pushed.Sample)
            shows.says(Pushed.SomethingWaits, mac)
            val leadsTo =
                onScreen().map { notice ->
                    assertNull(notice.actions)
                    assertNull(checkNotNull(notice.publicVersion).actions)
                    assertFalse(notice.allowSystemGeneratedContextualActions)
                    assertFalse(
                        checkNotNull(notice.publicVersion).allowSystemGeneratedContextualActions,
                    )
                    val leads = shadowOf(notice.contentIntent)
                    assertTrue(leads.flags and PendingIntent.FLAG_IMMUTABLE != 0)
                    val intent = leads.savedIntent
                    assertEquals(NoticeTapped::class.java.name, intent.component?.className)
                    intent.identifier
                }
            assertEquals("each to its own", 4, leadsTo.toSet().size)
        }

    @Test
    fun `where a name is missing the rest says enough`() =
        shown(list(1, waiting(12, WaitingKind.NeedsYou, "\u200b", "\n" to "water"))) {
            assertEquals("Needs you | Needs you, water | Studio", it.single().said())
        }

    @Test
    fun `a host without a name is still one`() =
        runBlocking {
            hosts.knows(studio.copy(name = " "))
            val shows = shows()
            shows.says(list(1, roses, hedge))
            val name = "a host without a name"
            assertEquals("2 sessions wait on $name | $name", said().first())
            assertEquals("Water the roses | Needs you, garden / water", said()[1])
        }

    /** A Hebrew name in the middle of the app's own words would else pull what is beside it over. */
    @Test
    fun `a name that is written from right to left stays by itself`() =
        shown(
            list(
                1,
                waiting(12, WaitingKind.NeedsYou, "a", "\u05d2\u05df" to "\u05de\u05d9\u05dd 1"),
            ),
        ) {
            val text = it.single().extras.getString(Notification.EXTRA_TEXT)
            assertNotEquals("Needs you, \u05d2\u05df / \u05de\u05d9\u05dd 1", text)
            val plain =
                text?.filterNot { sign ->
                    sign in '\u200e'..'\u200f' ||
                        sign in '\u202a'..'\u202e'
                }
            assertEquals("Needs you, \u05d2\u05df / \u05de\u05d9\u05dd 1", plain)
        }

    @Test
    fun `nothing that goes into Android's log names a host or what waits`() {
        val host = NoticeHost(studio.id, studio.name)
        assertEquals("NoticeHost", "$host")
        assertEquals("Tapped", "${Tapped(host.hash, 12)}")
    }
}
