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
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.StandardTestDispatcher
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
import org.junit.After as AfterEach

/**
 * The job as Android runs it, in an app that is only started for it, over what an earlier start left on
 * the phone: the lock is on, and nobody opens the app.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
internal class AddressJobTest : StartsApp() {
    private val app by lazy { ApplicationProvider.getApplicationContext<StartsAgain>() }
    private val address = PushAddress("https://push.example/two", "a key", "a secret")

    /** What the job does beside the main thread, by a clock that goes on with that of the phone. */
    private val beside = StandardTestDispatcher()
    private val told = Collections.synchronizedList(mutableListOf<PushRegistration>())

    /** What comes of a call. It is given what tells it to stop. */
    @Volatile
    private var answers: suspend (Job) -> PushDone = { PushDone.Done }
    private val notSent = PushFailed.Asked(AskFailed.NotSent)
    private val began = mutableListOf<Run>()

    /** That one runs is known to the whole process, which goes on to the next test. */
    @AfterEach
    fun allEnd() {
        began.forEach { it.isStopped() }
        passes(Duration.ofSeconds(2))
    }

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

    private fun disk(): NoticesDisk =
        runBlocking {
            app.hosts.notices
                .all()
                .getValue(HostId(studio.host.id))
        }

    private fun hostHas(): HostHas? =
        disk()
            .now.value.place
            ?.hostHas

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
            ServiceController.of(object : AddressJob({ calls }, beside) {}, null).create().get()
        private val params =
            Shadow.newInstanceOf(JobParameters::class.java).also {
                ReflectionHelpers.setField(it, "extras", extras)
            }
        val isOver get() = shadowOf(job).isJobFinished

        /** Whether it asked Android to be run once more. */
        val comesAgain get() = shadowOf(job).isRescheduleNeeded

        init {
            began += this
            assertTrue("it goes on beside the main thread", job.onStartJob(params))
        }

        /** Android has it stop. It says whether it is to come again. */
        fun isStopped(): Boolean = job.onStopJob(params)
    }

    /** Rust loads beside the main thread, and so does the job tell the hosts. Both come back to it. */
    private fun until(isSo: () -> Boolean) {
        val from = TimeSource.Monotonic.markNow()
        while (!isSo()) {
            check(from.elapsedNow() < 10.seconds) { "it did not come" }
            passes(Duration.ZERO)
            Thread.sleep(2)
        }
    }

    /** Both clocks go on by this [time], a step of one and then of the other. */
    private fun passes(time: Duration) {
        settles()
        repeat((time.toMillis() / STEP).toInt()) {
            beside.scheduler.advanceTimeBy(STEP)
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(STEP))
            settles()
        }
    }

    /** What the one has for the other is done, there and back. */
    private fun settles() =
        repeat(2) {
            beside.scheduler.runCurrent()
            shadowOf(Looper.getMainLooper()).idle()
        }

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
    fun `it stops the call after 23 seconds, and says itself what came of that`() {
        ranBefore()
        app.starts()
        answers = { stop ->
            stop.join()
            notSent
        }
        val run = Run(extras())
        until { told.size == 1 }
        passes(Duration.ofMillis(22_900))
        assertFalse(run.isOver)
        assertEquals(HostHas.Perhaps, hostHas())
        passes(Duration.ofMillis(100))
        assertTrue(run.isOver)
        assertTrue(run.comesAgain)
        assertEquals(HostHas.No, hostHas())
    }

    @Test
    fun `a call that does not stop either is given up, and what came of it stays uncertain`() {
        ranBefore()
        app.starts()
        answers = { awaitCancellation() }
        val run = Run(extras())
        until { told.size == 1 }
        passes(Duration.ofMillis(23_900))
        assertFalse(run.isOver)
        passes(Duration.ofMillis(100))
        assertTrue(run.isOver)
        assertFalse(run.comesAgain)
        assertEquals(HostHas.Perhaps, hostHas())
    }

    @Test
    fun `it is over after 25 seconds though Rust does not load, and comes again`() {
        ranBefore()
        val run = Run(extras())
        passes(Duration.ofMillis(24_900))
        assertFalse(run.isOver)
        passes(Duration.ofMillis(100))
        assertTrue(run.isOver)
        assertTrue(run.comesAgain)
        assertEquals(0, told.size)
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
        passes(Duration.ofMillis(900))
        assertFalse(second.isOver)
        assertEquals(1, told.size)
        answers = { PushDone.Done }
        isSlow.complete(notSent)
        until { second.isOver }
        assertEquals(2, told.size)
        assertFalse(second.comesAgain)
        assertEquals(HostHas.Yes, hostHas())
    }

    /** The push service gives out another address, and the app notes it before it plans the job. */
    private fun changes(to: String) {
        val now = PushAddress(to, address.key, address.secret)
        runBlocking { disk().notesAddress("an instance", now) }
        isDue()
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
            changes("https://push.example/$isStopped")
            passes(Duration.ofSeconds(1))
            assertEquals("not yet", 0, planned().size)
            if (isStopped) assertFalse("it is planned instead", run.isStopped())
            waits.complete(PushDone.Done)
            until { planned().isNotEmpty() }
            assertFalse(run.comesAgain)
            val end = planned().single().extras.getLong("end")
            assertEquals(SystemClock.elapsedRealtime() + THREE_DAYS.toMillis(), end)
            passes(Duration.ofSeconds(1))
            assertEquals("this one is still to be told", HostHas.No, hostHas())
        }
    }

    @Test
    fun `an address that comes while it runs, and that it tells, has nothing planned`() {
        ranBefore()
        app.starts()
        val extras = extras()
        app.getSystemService(JobScheduler::class.java).cancelAll()
        val run = Run(extras)
        isDue()
        until { run.isOver }
        assertEquals(HostHas.Yes, hostHas())
        assertFalse(run.comesAgain)
        assertEquals(0, planned().size)
        isDue()
        assertEquals("the next one is no part of it", 1, planned().size)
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

        /** In milliseconds. */
        const val STEP = 100L
    }
}
