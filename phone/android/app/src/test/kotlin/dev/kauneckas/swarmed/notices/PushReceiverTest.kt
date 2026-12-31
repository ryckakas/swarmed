package dev.kauneckas.swarmed.notices

import android.app.NotificationManager
import android.content.Intent
import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.lock.StartsAgain
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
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
import org.robolectric.shadows.ShadowLog
import org.robolectric.shadows.ShadowSystemClock
import java.time.Duration
import java.util.Collections
import java.util.concurrent.CountDownLatch
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * What the push library brings, as its broadcasts reach the app: one that Android has only just started
 * for it, over what an earlier start left on the phone, and that nobody opens.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
internal class PushReceiverTest : StartsApp() {
    @get:Rule
    val phone = LibraryAlone()

    private val app = ApplicationProvider.getApplicationContext<StartsAgain>()
    private val instance = Instance("an instance", A_REAL_KEY)
    private val address by lazy {
        val (key, secret) = phone.keysOf(instance)
        PushAddress("https://push.example/one", key, secret)
    }
    private val read = mutableListOf<ByteArray>()

    /** The app pairs with a host whose notices are on then, and is ended. */
    private fun ranBefore(kept: () -> KeptNotices = ::on) =
        runTest {
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            before.pairs(name = "Studio")
            val disk =
                before.hosts.notices
                    .all()
                    .getValue(studio.id())
            assertTrue(disk.change { kept() })
        }

    private fun on() =
        KeptNotices(isOn = true, place = Place(instance, address, HostHas.Yes, emptySet()))

    /** Has [does] done with a phone that knows [instance] by the token it is given. */
    private fun onPhone(does: (String) -> Unit) =
        phone.keystore.isThere { does(phone.registers(instance)) }

    private fun brings(
        what: String,
        token: String,
        with: Intent.() -> Unit = {},
    ) {
        val intent = Intent("org.unifiedpush.android.connector.$what").setPackage(app.packageName)
        app.sendBroadcast(intent.putExtra("token", token).apply(with))
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun encrypted(text: String) =
        encryptedAsAHost(text.toByteArray(), address.key, address.secret)

    private fun pushes(
        token: String,
        bytes: ByteArray = encrypted("what waits"),
    ) = brings("MESSAGE", token) { putExtra("bytesMessage", bytes) }

    /** The receiver works beside the main thread, and what it does may need that. */
    private fun until(isSo: () -> Boolean) {
        val from = TimeSource.Monotonic.markNow()
        while (!isSo()) {
            check(from.elapsedNow() < 10.seconds) { "it did not come" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(2)
        }
    }

    private fun titles(): List<String> =
        app
            .getSystemService(NotificationManager::class.java)
            .activeNotifications
            .map {
                it.notification.extras
                    .getString("android.title")
                    .orEmpty()
            }

    private fun kept(): KeptNotices =
        runBlocking {
            app.hosts.notices
                .all()
                .getValue(HostId(studio.host.id))
                .now.value
        }

    private fun says(pushed: Pushed) {
        app.madeUp.reads = { bytes ->
            read += bytes
            pushed
        }
    }

    private fun waits(number: Long = 1): Pushed {
        val wait = Wait(12, WaitingKind.NeedsYou, 100)
        val waiting = Waiting(wait, "Water the roses", "garden", "water", quiet = false)
        return Pushed.Waits(number, listOf(waiting), more = 0)
    }

    /** One comes after the other. So once a push is shown that came last, all before it is done. */
    private fun allIsDone(token: String) {
        says(Pushed.Sample)
        pushes(token)
        until { titlesAndTexts().any { "reach this phone" in it } }
    }

    private fun titlesAndTexts(): List<String> =
        app
            .getSystemService(NotificationManager::class.java)
            .activeNotifications
            .flatMap {
                val extras = it.notification.extras
                listOf(extras.getString("android.title"), extras.getString("android.text"))
            }.filterNotNull()

    @Test
    fun `an app that is only started for a push shows it, and does nothing else`() =
        onPhone { token ->
            ranBefore()
            says(waits())
            pushes(token)
            assertEquals("before it has loaded", emptyList<String>(), titles())
            app.starts()
            until { titles().isNotEmpty() }
            assertEquals(listOf("Water the roses"), titles())
            assertArrayEquals("what waits".toByteArray(), read.single())
            until { kept().told.number == 1L }
            assertEquals("keeps only [$A_REAL_KEY]", app.google.log.first())

            assertFalse("WebView", app.web.isLoaded)
            assertNull(
                "a page",
                checkNotNull(app.running.value)
                    .pages.alive.value.shown,
            )
            assertFalse("a link", app.madeUp.phones.any { it.isOpen })
            assertEquals("a link", emptyList<String>(), app.madeUp.links.flatMap { it.looks })
            assertEquals("the network", 0, app.networksWatched)
            assertEquals("the key of the lock", 0, app.locked.looksAtKey)
            assertFalse(app.lock.inUse.value)
        }

    /** Android may end the app right after the broadcast. The one after it looks at what is there. */
    @Test
    fun `an app that is only started for a host's last push has forgotten it once that is over`() =
        onPhone { token ->
            ranBefore()
            val folder = app.noBackupFilesDir.resolve("pages/${id()}")
            assertTrue(folder.resolve("a version").mkdirs())
            folder.resolve("drafts").writeText("what was typed")
            says(Pushed.NotPaired)
            app.starts()
            app.hasThreads()
            var isThere: Boolean? = null
            app.google.whenOver = { isThere = folder.exists() }
            pushes(token)
            allIsHeard()
            assertEquals(false, isThere)
            val host =
                app.hosts.all.value
                    .single()
            assertEquals(Stands.NotPaired, host.stands)
            until { "unregister an instance" in app.google.log }
            assertFalse("WebView", app.web.isLoaded)
            assertFalse("a link", app.madeUp.phones.any { it.isOpen })
            assertEquals("the network", 0, app.networksWatched)
            assertEquals("the key of the lock", 0, app.locked.looksAtKey)
        }

    @Test
    fun `the time for a push counts from when it came, and one that is too late says nothing`() =
        onPhone { token ->
            ranBefore()
            app.starts()
            val isHeldUp = CountDownLatch(1)
            val read = Collections.synchronizedList(mutableListOf<String>())
            app.madeUp.reads = { bytes ->
                read += String(bytes)
                when (read.last()) {
                    "the first" -> waits().also { isHeldUp.await() }
                    "the second" -> Pushed.SomethingWaits
                    else -> Pushed.Sample
                }
            }
            pushes(token, encrypted("the first"))
            until { read.size == 1 }
            pushes(token, encrypted("the second"))
            ShadowSystemClock.advanceBy(Duration.ofSeconds(9))
            isHeldUp.countDown()
            until { titles().isNotEmpty() }
            pushes(token, encrypted("the last"))
            until { titlesAndTexts().any { "reach this phone" in it } }
            assertEquals(listOf("the first", "the last"), read)
            assertEquals("nor does it say that something waits", 2, titles().size)
        }

    @Test
    fun `once the time is up the broadcast ends, and the next push makes it good`() =
        onPhone { token ->
            ranBefore()
            app.starts()
            app.hasThreads()
            val isHeldUp = CountDownLatch(1)
            val isSlow = CountDownLatch(1)
            app.madeUp.reads = { bytes ->
                when (String(bytes)) {
                    "before it" -> Pushed.Unknown.also { isHeldUp.await() }
                    "the slow one" -> waits(number = 1).also { isSlow.await() }
                    else -> waits(number = 2)
                }
            }
            pushes(token, encrypted("before it"))
            pushes(token, encrypted("the slow one"))
            ShadowSystemClock.advanceBy(Duration.ofMillis(7_900))
            isHeldUp.countDown()
            brings("UNREGISTERED", "another token")
            until { "another token is over" in app.google.log }
            assertEquals("the slow one is still at it", 1L, isSlow.count)
            assertEquals(emptyList<String>(), titles())
            isSlow.countDown()
            pushes(token, encrypted("the next"))
            until { kept().told.number == 2L }
            assertEquals(listOf("Water the roses"), titles())
        }

    @Test
    fun `what the phone cannot decrypt is not shown, and the address is not used again`() =
        onPhone { token ->
            ranBefore()
            says(waits())
            app.starts()
            val broken = encrypted("what waits")
            broken[broken.lastIndex] = (broken.last() + 1).toByte()
            pushes(token, broken)
            until { kept().place?.isSpent == true }
            pushes(token, "what waits".toByteArray())
            allIsDone(token)
            assertEquals("nobody reads it", 1, read.size)
            assertEquals(1, titles().size)
        }

    private fun logged() = ShadowLog.getLogsForTag("Swarmed").map { it.msg to it.throwable }

    @Test
    fun `what breaks leaves its kind alone in the log, and the next push is shown`() =
        onPhone { token ->
            ranBefore()
            app.starts()
            app.madeUp.reads = { error("a secret") }
            pushes(token)
            until { logged().isNotEmpty() }
            val said = "What the push library brought was not done: IllegalStateException"
            assertEquals(listOf(said to null), logged())
            allIsDone(token)
        }

    @Test
    fun `an address that is new or over is noted, and the one that is kept already is not`() =
        onPhone { token ->
            ranBefore()
            says(waits())
            app.starts()
            brings("NEW_ENDPOINT", token) { putExtra("endpoint", address.address) }
            allIsDone(token)
            assertEquals(false, kept().place?.isSpent)
            assertEquals(HostHas.Yes, kept().place?.hostHas)
            assertEquals("the host has it", 0, app.planned().size)
            val another = "https://push.example/two"
            brings("NEW_ENDPOINT", token) { putExtra("endpoint", another) }
            until { kept().place?.address?.address == another }
            assertEquals("the host is still to be told", HostHas.No, kept().place?.hostHas)
            until { app.planned().isNotEmpty() }
            assertTrue("with the same keys", kept().place?.address?.key == address.key)
            assertEquals(false, kept().place?.isSpent)
        }

    @Test
    fun `an end that the push service says is noted, and what is left of it goes with the next`() =
        onPhone { token ->
            ranBefore()
            app.starts()
            brings("UNREGISTERED", token)
            until { kept().place?.isSpent == true }
            assertFalse("$token is over" in app.google.log)
            brings("UNREGISTERED", token)
            until { "$token is over" in app.google.log }
        }

    @Test
    fun `what comes for a host whose notices are off is not shown, and is given up`() =
        onPhone { token ->
            ranBefore { KeptNotices() }
            says(waits())
            app.starts()
            pushes(token)
            until { "unregister an instance" in app.google.log }
            assertEquals(emptyList<String>(), titles())
            assertEquals("nobody reads it", 0, read.size)
        }

    /** One comes after the other, and nothing of a push is seen for this one. */
    private fun allIsHeard() {
        brings("UNREGISTERED", "another token")
        until { "another token is over" in app.google.log }
        shadowOf(Looper.getMainLooper()).idle()
    }

    /** The disk may have failed for a moment, or a newer version of the app wrote the file. */
    @Test
    fun `a host whose file cannot be read at one start loses nothing, and has all at the next`() =
        onPhone { token ->
            ranBefore()
            says(waits())
            app.starts()
            pushes(token)
            until { kept().told.number == 1L }
            val folder = app.noBackupFilesDir.resolve("hosts")
            val file = checkNotNull(folder.listFiles()).single()
            val whole = file.readText()
            app.google.log.clear()

            file.writeText("nobody reads this now")
            // As Android starts the app once more.
            app.onCreate()
            says(waits(number = 2))
            read.clear()
            pushes(token)
            brings("NEW_ENDPOINT", token) { putExtra("endpoint", "https://push.example/two") }
            allIsHeard()
            assertEquals(
                "no key goes, no instance",
                listOf("another token is over"),
                app.google.log,
            )
            assertEquals("nobody reads it", 0, read.size)
            assertEquals("that of before stays", listOf("Water the roses"), titles())

            file.writeText(whole)
            app.onCreate()
            assertEquals("keeps only [$A_REAL_KEY]", app.google.log.last())
            assertEquals("it is still told", 1L, kept().told.number)
            says(Pushed.Waits(number = 2, emptyList(), more = 0))
            pushes(token)
            until { titles().isEmpty() }
        }

    @Test
    fun `a push that was sent to no instance at all changes nothing`() =
        onPhone { token ->
            ranBefore()
            says(waits())
            app.starts()
            pushes("another token")
            brings(
                "NEW_ENDPOINT",
                "another token",
            ) { putExtra("endpoint", "https://push.example/") }
            allIsDone(token)
            assertEquals("nobody reads it", 1, read.size)
            assertEquals(false, kept().place?.isSpent)
        }

    private fun stand(): NoticesStand =
        runBlocking { checkNotNull(app.running.value).notices.stand(studio.id()).first() }

    /** The host's link comes up, and asks how notices stand. */
    private fun isLinked(host: MadeUpHost) {
        val link = app.madeUp.links.single()
        link.notices = host.by(Life())
        link.says(up)
        until { app.google.log.any { it.startsWith("register") } }
    }

    private fun lastAsked(): Instance {
        val (_, name, _, key) =
            app.google.log
                .last { it.startsWith("register") }
                .split(' ')
        return Instance(name, key)
    }

    @Test
    fun `the address that comes is the one that the host is told, with the phone's own keys`() =
        onPhone {
            ranBefore { KeptNotices(isOn = true) }
            app.starts()
            val host = MadeUpHost(MadeUpGoogle()).apply { key = A_REAL_KEY }
            isLinked(host)
            val asked = lastAsked()
            assertEquals(A_REAL_KEY, asked.signer)
            brings("NEW_ENDPOINT", phone.registers(asked)) {
                putExtra("endpoint", "https://push.example/three")
            }
            until { stand() is NoticesStand.On }
            val (key, secret) = phone.keysOf(asked)
            val told = checkNotNull(host.registered)
            assertEquals("https://push.example/three", told.address)
            assertEquals(listOf(key, secret), listOf(told.key, told.secret))
        }

    /** They turned the notices on, and left the app before Google had answered. */
    @Test
    fun `an address that comes once the link is gone is told by the job`() =
        onPhone {
            ranBefore { KeptNotices(isOn = true) }
            app.starts()
            val host = MadeUpHost(MadeUpGoogle()).apply { key = A_REAL_KEY }
            isLinked(host)
            app.madeUp.links
                .single()
                .rest()
            host.registers = { PushFailed.Asked(AskFailed.NotSent) }
            assertEquals(0, app.planned().size)
            brings("NEW_ENDPOINT", phone.registers(lastAsked())) {
                putExtra("endpoint", "https://push.example/three")
            }
            until { app.planned().isNotEmpty() }
            assertEquals("https://push.example/three", kept().place?.address?.address)
            until { host.told.size == 1 && kept().place?.hostHas == HostHas.No }
        }

    @Test
    fun `a phone without Google Play services says so, and one that Google does not answer too`() =
        onPhone {
            ranBefore { KeptNotices(isOn = true) }
            app.starts()
            val host = MadeUpHost(MadeUpGoogle()).apply { key = A_REAL_KEY }
            val expected =
                mapOf(
                    "ACTION_REQUIRED" to NoticesStand.NoPlayServices,
                    "NETWORK" to NoticesStand.GoogleNotReached,
                    "INTERNAL_ERROR" to NoticesStand.GoogleNotReached,
                )
            for ((reason, stand) in expected) {
                app.google.log.clear()
                isLinked(host)
                brings("REGISTRATION_FAILED", phone.registers(lastAsked())) {
                    putExtra("reason", reason)
                }
                until { stand() == stand }
                app.madeUp.links
                    .single()
                    .rest()
                until { stand() == NoticesStand.NotConnected || stand() == stand }
            }
            assertEquals(emptyList<Any>(), host.told)
        }
}
