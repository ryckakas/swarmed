package dev.kauneckas.swarmed.notices

import android.app.NotificationManager
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.LoadsWhenTold
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.lock.StartsAgain
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowLog
import org.robolectric.shadows.ShadowSystemClock
import org.robolectric.util.ReflectionHelpers
import java.time.Duration
import java.util.Collections
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * The job as Android runs it, in an app that is only started for it, over what an earlier start left on
 * the phone: the lock is on, and nobody opens the app.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
internal class AddressJobTest : StartsApp() {
    private val app by lazy { ApplicationProvider.getApplicationContext<StartsAgain>() }
    private val address = PushAddress("https://push.example/two", "a key", "a secret")
    private val told = Collections.synchronizedList(mutableListOf<PushRegistration>())

    /** What comes of a call. It is given what tells it to stop. */
    @Volatile
    private var answers: suspend (Job) -> PushDone = { PushDone.Done }
    private val notSent = PushFailed.Asked(AskFailed.NotSent)

    /** The app pairs with a host, is given another address for it, and is ended. */
    private fun ranBefore(place: Place = Place(Instance("an instance", A_REAL_KEY), address)) =
        runTest {
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            before.pairs(name = "Studio")
            val disk =
                before.hosts.notices
                    .all()
                    .getValue(studio.id())
            assertTrue(disk.change { KeptNotices(isOn = true, place = place) })
        }

    private fun hostHas(): HostHas? =
        runBlocking {
            app.hosts.notices
                .all()
                .getValue(HostId(studio.host.id))
                .now.value.place
                ?.hostHas
        }

    private fun planned(on: SwarmedApp = app): List<JobInfo> =
        on.getSystemService(JobScheduler::class.java).allPendingJobs

    /** The push service gave out another address. */
    private fun isDue() = runBlocking { AddressJob.isDue(app) }

    /** What Android gives a job that is planned just now. */
    private fun extras(): PersistableBundle {
        isDue()
        return planned().single().extras
    }

    /** One run of the job, as Android begins it. */
    private inner class Run(
        extras: PersistableBundle,
    ) {
        private val calls =
            CallsAtRest { _, to, stop ->
                told += to
                answers(stop)
            }
        private val job: JobService =
            ServiceController.of(object : AddressJob({ calls }) {}, null).create().get()
        private val params =
            Shadow.newInstanceOf(JobParameters::class.java).also {
                ReflectionHelpers.setField(it, "extras", extras)
            }
        val isOver get() = shadowOf(job).isJobFinished

        /** Whether it asked Android to be run once more. */
        val comesAgain get() = shadowOf(job).isRescheduleNeeded

        init {
            assertTrue("it goes on beside the main thread", job.onStartJob(params))
        }

        /** Android has it stop. It says whether it is to come again. */
        fun isStopped(): Boolean = job.onStopJob(params)
    }

    /** The job works beside the main thread, and comes back to it. */
    private fun until(isSo: () -> Boolean) {
        val from = TimeSource.Monotonic.markNow()
        while (!isSo()) {
            check(from.elapsedNow() < 10.seconds) { "it did not come" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(2)
        }
    }

    private fun passes(time: Duration) = shadowOf(Looper.getMainLooper()).idleFor(time)

    @Test
    fun `it is planned once for all hosts, for a phone with a network, and not over a restart`() {
        repeat(3) { isDue() }
        val job = planned().single()
        assertEquals(AddressJob::class.java.name, job.service.className)
        assertNotNull("it needs a network", job.requiredNetwork)
        assertFalse(job.isPersisted)
        assertFalse(job.isPeriodic)
        assertEquals(JobInfo.BACKOFF_POLICY_EXPONENTIAL, job.backoffPolicy)
        assertEquals(30_000, job.initialBackoffMillis)
    }

    @Test
    fun `another address takes the place of a job that waits, and its three days begin anew`() {
        val first = extras().getLong("end")
        assertEquals(SystemClock.elapsedRealtime() + THREE_DAYS.toMillis(), first)
        ShadowSystemClock.advanceBy(Duration.ofDays(2))
        assertEquals(first + Duration.ofDays(2).toMillis(), extras().getLong("end"))
    }

    @Test
    fun `an app that is closed and locked tells the host its address, and does nothing else`() {
        ranBefore()
        val run = Run(extras())
        passes(Duration.ofSeconds(2))
        assertEquals("before it has loaded", 0, told.size)
        app.starts()
        until { run.isOver }
        assertFalse(run.comesAgain)
        val registration = told.single()
        assertEquals(address.address, registration.address)
        assertEquals(A_REAL_KEY, registration.signer)
        assertEquals(HostHas.Yes, hostHas())

        assertEquals("a WebView", 0, app.web.opened.size)
        assertFalse("a link", app.madeUp.phones.any { it.isOpen })
        assertEquals("a link", emptyList<String>(), app.madeUp.links.flatMap { it.looks })
        assertEquals("the network", 0, app.networksWatched)
        assertEquals("the key of the lock", 0, app.locked.looksAtKey)
        assertFalse(app.lock.inUse.value)
        val notices = app.getSystemService(NotificationManager::class.java).activeNotifications
        assertEquals("a notice", 0, notices.size)
    }

    @Test
    fun `where the host has the address already it calls nobody`() {
        ranBefore(Place(Instance("an instance", A_REAL_KEY), address).taken(emptySet()))
        val run = Run(extras())
        app.starts()
        until { run.isOver }
        assertFalse(run.comesAgain)
        assertEquals(0, told.size)
    }

    @Test
    fun `it comes again where that may help, and no longer than for three days`() {
        ranBefore()
        app.starts()
        answers = { notSent }
        val extras = extras()
        for ((time, comesAgain) in listOf(0L to true, 1L to true, THREE_DAYS.toMillis() to false)) {
            ShadowSystemClock.advanceBy(Duration.ofMillis(time))
            val run = Run(extras)
            until { run.isOver }
            assertEquals("after $time", comesAgain, run.comesAgain)
        }
        assertEquals(3, told.size)
    }

    @Test
    fun `it does not come again where that would not help`() {
        ranBefore()
        app.starts()
        answers = { refused(409) }
        val run = Run(extras())
        until { run.isOver }
        assertFalse(run.comesAgain)
    }

    @Test
    fun `it is over after 25 seconds, and has the call say what came of it by then`() {
        ranBefore()
        app.starts()
        answers = { stop ->
            stop.join()
            notSent
        }
        val run = Run(extras())
        until { told.size == 1 }
        passes(Duration.ofMillis(24_900))
        assertFalse(run.isOver)
        assertEquals(HostHas.Perhaps, hostHas())
        passes(Duration.ofMillis(100))
        assertTrue(run.isOver)
        assertTrue(run.comesAgain)
        until { hostHas() == HostHas.No }
    }

    @Test
    fun `it is over by then too if the call does not stop, or if Rust does not load`() {
        ranBefore()
        val early = Run(extras())
        passes(Duration.ofSeconds(25))
        assertTrue(early.isOver)
        assertTrue(early.comesAgain)
        assertEquals(0, told.size)

        app.starts()
        val isSlow = CompletableDeferred<PushDone>()
        answers = { isSlow.await() }
        val slow = Run(extras())
        until { told.size == 1 }
        passes(Duration.ofSeconds(25))
        assertTrue(slow.isOver)
        assertTrue(slow.comesAgain)
        isSlow.complete(PushDone.Done)
        until { hostHas() == HostHas.Yes }
    }

    @Test
    @Config(application = LoadsWhenTold::class)
    fun `without Rust there is nothing that another go could do`() {
        val app = ApplicationProvider.getApplicationContext<LoadsWhenTold>()
        app.told.complete(Loaded.Failed(IllegalStateException()))
        runBlocking { AddressJob.isDue(app) }
        val run = Run(planned(app).single().extras)
        until { run.isOver }
        assertFalse(run.comesAgain)
        assertEquals(0, told.size)
    }

    @Test
    fun `stopped by Android, it gives up the call and comes again as long as it has time`() {
        ranBefore()
        app.starts()
        answers = { stop ->
            stop.join()
            notSent
        }
        val extras = extras()
        val run = Run(extras)
        until { told.size == 1 }
        assertTrue(run.isStopped())
        until { hostHas() == HostHas.No }
        passes(Duration.ofMinutes(1))
        assertFalse("nor does it say so once more", run.isOver)

        val late = Run(extras)
        until { told.size == 2 }
        ShadowSystemClock.advanceBy(THREE_DAYS)
        assertFalse(late.isStopped())
        until { hostHas() == HostHas.No }
    }

    /** Else the second would find nothing to do, though the first has yet to say that it told nobody. */
    @Test
    fun `one that comes again waits until the one before has noted what came of its call`() {
        ranBefore()
        app.starts()
        val isSlow = CompletableDeferred<PushDone>()
        answers = { isSlow.await() }
        val first = Run(extras())
        until { told.size == 1 }
        assertTrue(first.isStopped())

        val second = Run(extras())
        passes(Duration.ofSeconds(1))
        assertFalse(second.isOver)
        assertEquals(1, told.size)
        answers = { PushDone.Done }
        isSlow.complete(notSent)
        until { second.isOver }
        assertEquals(2, told.size)
        assertFalse(second.comesAgain)
        assertEquals(HostHas.Yes, hostHas())
    }

    /** To plan it at once would have Android stop the one that runs, and with it the call. */
    @Test
    fun `an address that comes while it runs has it planned anew once it is over`() {
        ranBefore()
        app.starts()
        val extras = extras()
        for (isStopped in listOf(false, true)) {
            app.getSystemService(JobScheduler::class.java).cancelAll()
            told.clear()
            val waits = CompletableDeferred<PushDone>()
            answers = { waits.await() }
            val run = Run(extras)
            until { told.size == 1 }
            isDue()
            passes(Duration.ofSeconds(1))
            assertEquals("not yet", 0, planned().size)
            if (isStopped) assertFalse("it is planned instead", run.isStopped())
            waits.complete(notSent)
            until { planned().isNotEmpty() }
            assertFalse(run.comesAgain)
            val end = planned().single().extras.getLong("end")
            assertEquals(SystemClock.elapsedRealtime() + THREE_DAYS.toMillis(), end)
            until { hostHas() == HostHas.No }
        }
    }

    @Test
    fun `what breaks leaves its kind alone in the log, and the next address has it run again`() {
        ranBefore()
        app.starts()
        answers = { error("a secret") }
        val run = Run(extras())
        until { run.isOver }
        assertFalse(run.comesAgain)
        val logged = ShadowLog.getLogsForTag("Swarmed").map { it.msg to it.throwable }
        assertEquals(
            listOf("No host was told of an address: IllegalStateException" to null),
            logged,
        )
        isDue()
        assertEquals(1, planned().size)
    }

    private companion object {
        val THREE_DAYS: Duration = Duration.ofDays(3)
    }
}
