package dev.kauneckas.swarmed.lock

import android.app.Activity
import android.app.KeyguardManager
import android.app.NotificationManager
import android.os.Looper
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.notices.AddressJob
import dev.kauneckas.swarmed.notices.HearsPushes
import dev.kauneckas.swarmed.notices.HostHas
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.notices.begunWith
import dev.kauneckas.swarmed.notices.planned
import dev.kauneckas.swarmed.page.ScriptedPage
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowBiometricPrompt
import java.io.File
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import kotlin.time.toJavaDuration

/**
 * What the lock is there for: before whoever holds the phone has shown who they are, the app loads
 * nothing, calls nobody and says nothing of a host. All of it but the edges is the app itself, which
 * finds a host and its page on the phone, from an earlier start.
 *
 * There is one exception, which [AddressJob] tells of: a host whose notices go somewhere else now is told
 * that, and nothing else.
 *
 * What the app has in memory by then is the object of the page, made ready so that the page is there as
 * soon as before the lock. It is in no WebView, and none is loaded for it.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
class NothingBeforeTheProofTest : StartsApp() {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val app = ApplicationProvider.getApplicationContext<StartsAgain>()

    /** What the app has done since its start, and what it says of its host now. */
    private data class Did(
        val webViews: Int = 0,
        val openPhones: Int = 0,
        val linksAtRest: List<Boolean> = listOf(true),
        /** How often a link was told to try, or to rest. */
        val linksTold: List<String> = emptyList(),
        val networksWatched: Int = 0,
        /** The hosts that were called while the app was not open: the one exception. */
        val calledAtRest: List<HostId> = emptyList(),
        val saysOfTheHost: List<String> = emptyList(),
    )

    private fun did(): Did {
        compose.waitForIdle()
        return Did(
            webViews = app.web.opened.size,
            openPhones = app.madeUp.phones.count { it.isOpen },
            linksAtRest = app.madeUp.links.map { it.beganAtRest },
            linksTold = app.madeUp.links.flatMap { it.looks },
            networksWatched = app.networksWatched,
            calledAtRest = app.madeUp.calledAtRest.toList(),
            saysOfTheHost = said().filter { NAME in it },
        )
    }

    /** All that is written or read out in any window of the app, with what is there [forNobody]. */
    private fun said(forNobody: Boolean = true): List<String> =
        compose
            .onAllNodes(SemanticsMatcher("anything") { true }, useUnmergedTree = forNobody)
            .fetchSemanticsNodes()
            .flatMap { it.config.words() }

    private fun SemanticsConfiguration.words(): List<String> =
        listOfNotNull(
            getOrNull(SemanticsProperties.PaneTitle),
            getOrNull(SemanticsProperties.StateDescription),
        ) +
            getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }

    /** The app pairs with a host and shows its page, and is ended. */
    private fun ranBefore() =
        runTest {
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            before.pairs(name = NAME)
            before.hosts.hasNotices(studio, INSTANCE)
            before.comes()
            before.view.draws()
            before.view.says(look("dark"))
            runCurrent()
        }

    private fun opens(): ActivityScenario<MainActivity> {
        ranBefore()
        app.starts()
        return ActivityScenario.launch(MainActivity::class.java).also { compose.waitForIdle() }
    }

    private fun ActivityScenario<MainActivity>.isAwayFor(minutes: Int) {
        moveToState(Lifecycle.State.CREATED)
        shadowOf(Looper.getMainLooper()).idleFor(minutes.minutes.toJavaDuration())
        moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }

    @Test
    fun `a start does nothing before the proof, and then all of it once`() {
        opens().use {
            assertEquals(Did(), did())
            provesInTheDialog()
            assertEquals(once, did().copy(saysOfTheHost = emptyList()))
        }
    }

    @Test
    fun `what another app shares meanwhile is kept, and nothing is begun or said by it`() {
        opens().use {
            compose.runOnUiThread {
                app.shares.comes(Shares.Came("Water the roses", emptyList()))
                app.shares.comes(Shares.Came(null, emptyList()))
            }
            assertEquals(Did(), did())
            // The line has its place above the page already, for nobody: neither drawn nor read out.
            val before = said(forNobody = false)
            val words = listOf("shared", "roses", "taken")
            assertEquals(emptyList<String>(), words.filter { word -> before.any { word in it } })
            val waits = checkNotNull(app.shares.waiting.value.first)
            assertEquals(1L, waits.number)
            provesInTheDialog()
            compose.runOnUiThread { app.shares.knows() }
            assertEquals(once, did().copy(saysOfTheHost = emptyList()))
            val says = "Something was shared from another app"
            assertTrue("${said()}", said().any { line -> says in line })
        }
    }

    @Test
    fun `before the proof the page is an object in memory, and WebView is not even loaded`() {
        opens().use {
            val pages = checkNotNull(app.running.value).pages
            val page = checkNotNull(pages.alive.value.shown) { "the user would wait for it" }
            assertTrue("it has what the phone keeps", page.sight.value.isLoaded)
            assertFalse("WebView", app.web.isLoaded)
            assertEquals(Did(), did())
            provesInTheDialog()
            compose.waitForIdle()
            assertTrue(app.web.isLoaded)
            assertSame(
                page,
                pages.alive.value.all
                    .single(),
            )
        }
    }

    @Test
    fun `without a screen lock there is nobody to ask, and it does all of it at once`() {
        app.locked.hasScreenLock = false
        opens().use {
            assertEquals(once, did().copy(saysOfTheHost = emptyList()))
            assertNull(ShadowBiometricPrompt.getCurrentPrompt())
        }
    }

    /** The user said so on the other computer, and has the phone locked meanwhile. */
    @Test
    fun `a host that says yes while the app is locked has its link wait for the proof`() {
        app.locked.key = KeySays.Usable
        opens().use { scenario ->
            val ready = runBlocking { app.hosts.ready(mac) }
            val attempt = (ready as Ready.Go).attempt
            runBlocking { attempt.numberCame("Mac") }
            app.locked.key = KeySays.NotProven
            scenario.isAwayFor(minutes = 6)
            runBlocking { assertTrue(attempt.paired() is Saved.Yes) }
            // The link before it is over, and with it the page of its host.
            val now = did().copy(webViews = 0, networksWatched = 0)
            assertEquals(Did(), now)
            assertEquals("the page of the new one is not loaded", 1, app.web.opened.size)
            provesInTheDialog()
            val after = did()
            assertEquals(listOf("try"), after.linksTold)
            assertEquals(1, after.openPhones)
        }
    }

    @Test
    fun `back after more than five minutes the page and the link wait for the proof`() {
        app.locked.key = KeySays.Usable
        opens().use { scenario ->
            val page = app.web.opened.single()
            compose.runOnUiThread {
                page.draws()
                page.says(ScriptedPage.DRAFTS)
                page.says(ScriptedPage.draft("1/message/12", "Please water the roses"))
            }
            val before = did().copy(saysOfTheHost = emptyList())
            app.locked.key = KeySays.NotProven
            scenario.isAwayFor(minutes = 6)
            val rests = before.copy(linksTold = before.linksTold + "rest")
            assertEquals(rests, did())
            provesInTheDialog()
            val told = rests.linksTold + "try"
            val after = did()
            assertEquals(told, after.linksTold)
            assertEquals(before.networksWatched + 1, after.networksWatched)
            assertSame(page, app.web.opened.single())
            assertFalse(page.isClosed)
        }
    }

    @Test
    @Config(shadows = [ThrowingAndroid.Dialog::class])
    fun `where Android throws at its dialog the app stays locked, and a press asks again`() =
        assertStaysLocked(android = 36) { provesInTheDialog() }

    @Test
    fun `where Android throws at its screen for the PIN it is the same`() =
        assertStaysLocked(android = 29) {
            val opened = checkNotNull(shadowOf(it).nextStartedActivityForResult)
            val registry = it.activityResultRegistry
            assertTrue(registry.dispatchResult(opened.requestCode, Activity.RESULT_OK, null))
        }

    /** As the app asks by the way that this version of [android] has, and the user then [proves] it. */
    private fun assertStaysLocked(
        android: Int,
        proves: (MainActivity) -> Unit,
    ) {
        shadowOf(app.getSystemService(KeyguardManager::class.java)).setIsDeviceSecure(true)
        app.locked.beside.isHeldUp = true
        opens().use { scenario ->
            scenario.onActivity { app.lock.resumes(asksOver(it, android)) }
            ThrowingAndroid.isThere {
                asksOnlyOnAPress()
                assertEquals("until the proof", Did(), did())
                scenario.onActivity(proves)
                assertEquals(once, did().copy(saysOfTheHost = emptyList()))
                ThrowingAndroid.isSo = true
                assertStaysOn()
            }
        }
    }

    /** Android throws three times. The fourth time it asks. */
    private fun asksOnlyOnAPress() {
        app.locked.beside.isHeldUp = false
        for (times in 1..3) {
            assertEquals("time $times", Did(), did())
            assertEquals("time $times", LockStands.Asking(), app.lock.stands.value)
            assertFalse("time $times", app.lock.inUse.value)
            assertEquals("how often it was asked", times, ThrowingAndroid.times)
            ThrowingAndroid.isSo = times < 3
            compose.onNodeWithText("Unlock").performClick()
        }
    }

    private fun assertStaysOn() {
        val asked = ThrowingAndroid.times
        compose.runOnUiThread { app.lock.turnOff() }
        assertEquals("it was asked", asked + 1, ThrowingAndroid.times)
        val says = SwitchStands(isOn = true, SwitchStands.Says.CannotAsk)
        assertEquals(says, app.lock.switch.stands.value)
        assertTrue("on the disk", SwitchFile(File(app.noBackupFilesDir, "lock")).read().isOn)
        assertTrue("the app stays open", app.lock.inUse.value)
    }

    /** What the push library brings has this done, whether the app is locked or not. */
    private fun hears(what: suspend HearsPushes.() -> Unit) {
        val notices = checkNotNull(app.running.value).notices
        runBlocking { notices.hears.does(what) }
        compose.waitForIdle()
    }

    private fun kept() =
        app.hosts.notices.hosts.value
            .getValue(HostId(studio.host.id))
            .now.value

    /** The push service says that this is the address now. Android then runs what the app has planned. */
    private fun isAt(address: String) {
        hears { address(INSTANCE, PushAddress(address, "for them", "for this phone")) }
        for (planned in app.planned()) {
            val job = Robolectric.buildService(AddressJob::class.java).create().get()
            assertTrue(job.onStartJob(begunWith(planned.extras)))
            val from = TimeSource.Monotonic.markNow()
            while (!shadowOf(job).isJobFinished) {
                check(from.elapsedNow() < 10.seconds) { "the job is not over" }
                shadowOf(Looper.getMainLooper()).idle()
                Thread.sleep(2)
            }
        }
    }

    @Test
    fun `another address while it is locked has its host told that by one call, and no more`() {
        val told = mutableListOf<PushRegistration>()
        app.madeUp.toldAtRest = { _, to -> PushDone.Done.also { told += to } }
        opens().use {
            isAt("another")
            assertEquals(Did(calledAtRest = listOf(HostId(studio.host.id))), did())
            assertEquals("another", told.single().address)
            assertEquals(HostHas.Yes, kept().place?.hostHas)
            assertEquals("a notice", 0, app.notices().size)

            provesInTheDialog()
            val after = did().copy(calledAtRest = emptyList(), saysOfTheHost = emptyList())
            assertEquals("the proof is as good as ever", once, after)
        }
    }

    @Test
    fun `an address that the host has already calls nobody while the app is locked`() {
        opens().use {
            isAt("the way here")
            assertEquals(0, app.planned().size)
            assertEquals(Did(), did())
        }
    }

    @Test
    fun `the last push of a host has the locked app forget it, and call or load nothing`() {
        app.madeUp.reads = { Pushed.NotPaired }
        opens().use {
            hears { message(INSTANCE, ByteArray(0)) }
            val stands =
                app.hosts.all.value
                    .single()
                    .stands
            assertEquals(Stands.NotPaired, stands)
            assertEquals("its link is over", Did(linksAtRest = emptyList()), did())
            assertFalse("WebView", app.web.isLoaded)
            assertEquals(0, app.planned().size)
        }
    }

    private fun StartsAgain.notices() =
        getSystemService(NotificationManager::class.java).activeNotifications

    /** What there is of all of it once the app is open. */
    private val once =
        Did(webViews = 1, openPhones = 1, linksTold = listOf("try"), networksWatched = 1)

    private companion object {
        const val NAME = "Studio"
        const val INSTANCE = "an instance"
    }
}
