package dev.kauneckas.swarmed.notices

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.PersistableBundle
import android.os.SystemClock
import android.util.Log
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.SwarmedApp
import kotlinx.coroutines.CompletableJob
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.seconds

/**
 * Has the hosts told of an address that the push service gave out while nobody had the app open. Android
 * starts the app for it once the phone has a network. There is one job for all hosts ([TellsAddresses]).
 *
 * **It is the one exception to the rule that no host hears of the app before the user has proven who they
 * are.** All that it may do is tell a host that is paired where its notices go now. It asks the host
 * nothing, opens no page and no link that is kept, shows nothing, and does not ask the lock. **Nothing
 * else may be done in here or by [CallsAtRest]:** whatever else a host is to hear waits for the user.
 *
 * **When it ends.** After [LONGEST] at the latest, whatever is slow. If another go may help, Android plans
 * it again with growing pauses, for [TRIES_FOR] after the last address came. Then, and after a restart of
 * the phone, the next link settles it, as it does all that is not certain.
 *
 * What it goes by is in Android's documentation of `JobScheduler`, `JobService` and Doze:
 *
 * - **To plan a job takes the place of one with the same number that waits, and stops one that runs.** A
 *   stopped one would no longer hear what a host answers, and Google may change the addresses of several
 *   hosts one after the other. So an address that comes meanwhile has the job planned once it is over.
 * - **One that is to come again keeps what it was planned with,** so the end of its time is among that. The
 *   pauses begin with 30 seconds, and each is twice as long as the one before, up to five hours.
 * - **After it is stopped it has to end, and need not say so.** Android stops it when the network goes, and
 *   takes from the answer whether it is to come again. What came of a call is not known by then. So it does
 *   come again, and finds out from the disk whether there is anything left to do.
 * - **Android allows ten minutes,** and keeps the phone awake for as long as it runs. Both its calls are on
 *   the main thread, and have to be over within seconds.
 * - **While the phone sleeps no job runs** but in the short times that Android has for that, which come
 *   ever less often. One that runs then comes again in the next of them, without the pauses.
 */
internal open class AddressJob(
    private val calls: (Running) -> CallsAtRest,
    /** Where it tells the hosts, which reads and writes the disk. */
    private val beside: CoroutineDispatcher = Dispatchers.IO,
) : JobService() {
    /** On Android's main thread, as all that is said here of the job. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var stop: CompletableJob = Job()
    private var waits: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        runs = true
        val stop = Job()
        this.stop = stop
        waits =
            scope.launch {
                // Too slow is as good as stopped: the disk says the next time what is left.
                val isWorthIt = withTimeoutOrNull(LONGEST) { goes(stop) } ?: true
                stop.complete()
                val isAnew = isOver()
                jobFinished(params, isWorthIt && !isAnew && params.hasTime())
                // Android may not have heard yet that this one is over. It then stops what has ended.
                if (isAnew) plans(this@AddressJob)
            }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        waits?.cancel()
        stop.complete()
        val isAnew = isOver()
        if (isAnew) plans(this)
        return !isAnew && params.hasTime()
    }

    /** One go, beside the main thread. Whoever waits for it may go. It says whether another may help. */
    private suspend fun goes(stop: Job): Boolean {
        val app = applicationContext as SwarmedApp
        app.rust.first { it != null }
        // Without Rust there is nobody to call, now or later.
        val running = app.running.value ?: return false
        val go =
            scope.async(beside) {
                runCatching { ONE.withLock { running.tells(app).all(stop) } }
                    .onFailure(::broke)
                    .getOrDefault(false)
            }
        return go.await()
    }

    private fun Running.tells(app: SwarmedApp) =
        TellsAddresses(hosts.notices, calls(this), app.version) { Tray(app).lets().off }

    /** Else nobody would know why a host has no address. What it says itself may name a secret. */
    private fun broke(why: Throwable) {
        Log.w("Swarmed", "No host was told of an address: ${why.javaClass.simpleName}")
    }

    private fun JobParameters.hasTime(): Boolean =
        SystemClock.elapsedRealtime() < extras.getLong(END)

    companion object {
        /** More than the 20 seconds that a call may take, with some for the start of the app. */
        private val LONGEST = 25.seconds
        private val TRIES_FOR = 3.days

        /** Google's library in the app numbers its jobs by checksums, which are far higher. */
        private const val NUMBER = 1

        /**
         * When its time is up, by the clock that runs on while the phone sleeps and that nobody sets. It
         * begins anew as the phone restarts, but no job is left then.
         */
        private const val END = "end"

        /** One go after the other: one that was stopped may still have to note what came of it. */
        private val ONE = Mutex()

        /** Whether it runs, and whether an address came meanwhile. Both are the main thread's alone. */
        private var runs = false
        private var isToComeAnew = false

        /** The push service gave out another address, which is on the disk by now. */
        suspend fun isDue(context: Context) =
            withContext(Dispatchers.Main.immediate) {
                if (runs) isToComeAnew = true else plans(context)
            }

        private fun isOver(): Boolean =
            isToComeAnew.also {
                runs = false
                isToComeAnew = false
            }

        private fun plans(context: Context) {
            val end = SystemClock.elapsedRealtime() + TRIES_FOR.inWholeMilliseconds
            val job =
                JobInfo
                    .Builder(NUMBER, ComponentName(context, AddressJob::class.java))
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                    .setBackoffCriteria(
                        JobInfo.DEFAULT_INITIAL_BACKOFF_MILLIS,
                        JobInfo.BACKOFF_POLICY_EXPONENTIAL,
                    ).setExtras(PersistableBundle().apply { putLong(END, end) })
                    .build()
            context.getSystemService(JobScheduler::class.java).schedule(job)
        }
    }
}
