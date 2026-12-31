package dev.kauneckas.swarmed.notices

import android.app.NotificationManager
import android.os.Looper
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.UnreadHosts
import dev.kauneckas.swarmed.lock.KeySays
import dev.kauneckas.swarmed.lock.StartsAgain
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlin.time.toJavaDuration

/** What the last push of a host does in the whole app, from its words to the notices on the screen. */
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
internal class LastPushTest : StartsApp() {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val app = ApplicationProvider.getApplicationContext<StartsAgain>()
    private val hears get() = checkNotNull(app.running.value).notices.hears

    /** Two hosts have had their pages and have their notices on, and the app is ended. */
    private fun ranBefore() =
        runTest {
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            for ((code, name) in listOf(mac to "Mac", studio to "Studio")) {
                before.pairs(code, name)
                before.comes()
                before.draws()
                val address = PushAddress("the way to $name", "its key", "its secret")
                val place = Place(Instance(name, A_KEY), address, HostHas.Yes, emptySet())
                val disk =
                    before.hosts.notices
                        .all()
                        .getValue(code.id())
                assertTrue(disk.change { KeptNotices(isOn = true, place = place) })
            }
        }

    /** What waits on each comes, and is on the screen. */
    private fun bothWait() {
        app.madeUp.reads = { bytes -> waits("$bytes", session = bytes.first().toLong()) }
        pushes("Studio", 1)
        pushes("Mac", 2)
        assertEquals(2, onScreen().size)
    }

    private fun lastPush() {
        app.madeUp.reads = { Pushed.NotPaired }
        pushes("Studio", 3)
    }

    /** As the app's receiver does, which ends the broadcast after that. */
    private fun pushes(
        instance: String,
        byte: Byte,
    ) = runBlocking { hears.does { message(instance, byteArrayOf(byte)) } }

    private fun waits(
        title: String,
        session: Long,
    ): Pushed {
        val waiting = Waiting(Wait(session, WaitingKind.NeedsYou, 100), title, "a", "b", false)
        return Pushed.Waits(session, listOf(waiting), more = 0)
    }

    private fun onScreen(code: MadeUpCode? = null): List<String> =
        app
            .getSystemService(NotificationManager::class.java)
            .activeNotifications
            .map { it.tag }
            .filter { code == null || it.startsWith(code.id().hashed()) }

    private fun folder(code: MadeUpCode) = File(app.noBackupFilesDir, "pages/${id(code)}")

    private fun file(code: MadeUpCode) = File(app.noBackupFilesDir, "hosts/${id(code)}.json")

    /** At once, without the main thread having done anything more. */
    private fun assertGone() {
        assertEquals("its notices", emptyList<String>(), onScreen(studio))
        assertFalse("its folder", folder(studio).exists())
        assertTrue("its file", "\"unpaired\"" in file(studio).readText())
        assertTrue("Google", "unregister Studio" in app.google.log)
        assertEquals("the other's notices", 1, onScreen(mac).size)
        assertTrue("the other's folder", folder(mac).isDirectory)
        assertFalse("nor does Google hear of it", "unregister Mac" in app.google.log)
        val stands =
            app.hosts.all.value
                .associate { it.name to it.stands }
        assertEquals(mapOf("Mac" to Stands.Paired, "Studio" to Stands.NotPaired), stands)
    }

    @Test
    fun `in an app that was only started for it all of the host is gone, and nothing begins`() {
        ranBefore()
        app.starts()
        shadowOf(Looper.getMainLooper()).idle()
        bothWait()
        lastPush()
        assertGone()
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse("WebView", app.web.isLoaded)
        assertNull(
            "a page",
            checkNotNull(app.running.value)
                .pages.alive.value.shown,
        )
        assertFalse("a call", app.madeUp.phones.any { it.isOpen })
        assertEquals("a link", emptyList<String>(), app.madeUp.links.flatMap { it.looks })
        assertEquals("the network", 0, app.networksWatched)
        assertEquals("the key of the lock", 0, app.locked.looksAtKey)
    }

    @Test
    fun `behind the lock with its page alive the page ends too, and the lock is not asked`() {
        ranBefore()
        app.locked.key = KeySays.Usable
        app.starts()
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.waitForIdle()
            val page = app.web.opened.single()
            scenario.moveToState(Lifecycle.State.CREATED)
            app.locked.key = KeySays.NotProven
            shadowOf(Looper.getMainLooper()).idleFor(6.minutes.toJavaDuration())
            val looks = app.locked.looksAtKey
            assertFalse(app.lock.inUse.value)
            bothWait()
            lastPush()
            assertGone()
            assertEquals("the lock is not asked", looks, app.locked.looksAtKey)
            page.says(look("from a page that is still there"))
            assertFalse("and no page brings it back", folder(studio).exists())

            // Its screen closes it as soon as it draws again, and the lock is still before the user then.
            scenario.moveToState(Lifecycle.State.RESUMED)
            compose.waitForIdle()
            assertFalse(app.lock.inUse.value)
            assertTrue(page.isClosed)
            assertFalse(page.hasRenderer)
            assertEquals("", app.web.profiles[page.profile])
            assertEquals("no other is made", 1, app.web.opened.size)
        }
    }

    @Test
    fun `before the user its page goes, and they see that the phone is not paired`() {
        ranBefore()
        app.locked.hasScreenLock = false
        app.starts()
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.waitForIdle()
            val page = app.web.opened.single()
            bothWait()
            lastPush()
            assertGone()
            compose.waitForIdle()
            assertTrue(page.isClosed)
            val shown = app.hosts.shown.value as Shown.OnHost
            assertEquals(studio.id(), shown.host.id)
            assertEquals(revoked, shown.link.value)
        }
    }

    /** What a write meets is the same as with a full disk. */
    @Test
    fun `where the disk does not take it all of it stays, also the notice, until it does`() {
        ranBefore()
        app.starts()
        shadowOf(Looper.getMainLooper()).idle()
        bothWait()
        val inTheWay = File("${file(studio)}.new/x").apply { mkdirs() }
        lastPush()
        assertEquals(1, onScreen(studio).size)
        assertTrue(folder(studio).isDirectory)
        assertFalse("unregister Studio" in app.google.log)

        inTheWay.parentFile?.deleteRecursively()
        val from = TimeSource.Monotonic.markNow()
        while (onScreen(studio).isNotEmpty() || folder(studio).exists()) {
            check(from.elapsedNow() < 10.seconds) { "it did not go" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(5)
        }
        shadowOf(Looper.getMainLooper()).idle()
        assertGone()
    }

    /** What the app does with what comes, over [screen], where a test says how the files go. */
    private fun hears(
        screen: StartsNotices,
        google: ScriptedPushes = ScriptedPushes(),
        beside: CoroutineDispatcher = Dispatchers.Unconfined,
        forgottenGo: suspend () -> Unit = { error("nothing goes") },
        reads: () -> Pushed,
    ) = HearsPushes(
        kept = screen.hosts.notices,
        addresses = LibraryAddresses({ google }, beside),
        reads = { reads() },
        shows = screen.shows(),
        follows = HearsPushes.Follows(forgottenGo) { error("no address came") },
        beside = beside,
    )

    /** The broadcast is over after this, and with that Android may end the app. */
    @Test
    fun `whoever brings it is let go once the files are gone, and for no other push`() =
        runBlocking {
            val screen = StartsNotices()
            val name = with(screen) { studio.instance() }
            val order = screen.hosts.log
            screen.hosts.saysNotPaired = {
                screen.disks
                    .getValue(it)
                    .now.value = KeptNotices(isGone = true)
            }
            val areGone = CompletableDeferred<Unit>()
            val goes =
                suspend {
                    order += "the files go, after ${screen.onScreen(screen.studio).size} notices"
                    areGone.await()
                }
            var said: Pushed = Pushed.Unknown
            val hears = hears(screen, forgottenGo = goes) { said }
            val waits = screen.list(1, screen.roses)
            for (other in listOf(waits, Pushed.Sample, Pushed.SomethingWaits, Pushed.Unknown)) {
                said = other
                hears.does { message(name, ByteArray(0)) }
            }
            assertEquals(emptyList<String>(), order)
            said = Pushed.NotPaired
            val brings = async { hears.does { message(name, ByteArray(0)) } }
            yield()
            assertFalse(brings.isCompleted)
            assertEquals(listOf("not paired by $name", "the files go, after 0 notices"), order)
            areGone.complete(Unit)
            brings.await()
        }

    @Test
    fun `one that comes while a host's file is not read is lost, and asks for nothing`() =
        runBlocking {
            val screen = StartsNotices()
            screen.hosts.unread = UnreadHosts(setOf("a host"), emptySet())
            val google = ScriptedPushes()
            hears(screen, google) { error("nobody reads it") }.message("its instance", ByteArray(0))
            assertEquals(emptyList<String>(), google.log)
            assertEquals(emptyList<String>(), screen.hosts.log)
        }
}
