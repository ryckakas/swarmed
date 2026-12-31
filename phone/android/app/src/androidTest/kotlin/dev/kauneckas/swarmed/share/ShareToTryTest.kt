package dev.kauneckas.swarmed.share

import android.app.Application
import android.app.Instrumentation
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.AndroidJUnitRunner
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.Networks
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.pairsWithNobody
import dev.kauneckas.swarmed.hosts.soon
import dev.kauneckas.swarmed.page.tell
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.loadRust
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import kotlin.time.Duration.Companion.minutes

/**
 * Shows Swarmed's own UI in the app for somebody who wants to share something into it, from any other app
 * on the phone. **It does nothing but in a run of its own,** which names how many minutes it is to go on,
 * and where on the phone the UI is:
 *
 * ```sh
 * pnpm build && adb -s <serial> push ui/dist /data/local/tmp/ui
 * adb -s <serial> shell am instrument -w -r -e minutes 10 -e ui /data/local/tmp/ui \
 *     -e class dev.kauneckas.swarmed.share.ShareToTryTest \
 *     dev.kauneckas.swarmed.dev.test/dev.kauneckas.swarmed.share.RunnerToTry
 * ```
 *
 * - **The app is all its own but for the host,** a [HostToTry] that does nothing of what it is asked. The run
 *   prints each command that it was asked for. So it shows by what is not among them that a share is sent
 *   nowhere.
 * - **The test build is paired with nobody after it,** and keeps what the page typed and what waits. To see
 *   what is left of a share without its host, start the app then as usual. Remove it before the other
 *   tests run.
 */
@RunWith(AndroidJUnit4::class)
class ShareToTryTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext

    @Test
    fun the_app_shows_swarmed_s_own_ui_for_as_long_as_the_run_says() {
        val its = app as? AppToTry
        if (its == null) {
            tell("NOT DONE here: something to share into, since the run is not of $RUNNER")
            return
        }
        soon { its.pairsWithNobody() }
        app.startActivity(
            Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        val end =
            SystemClock.elapsedRealtime() + argument("minutes").toInt().minutes.inWholeMilliseconds
        var told = 0
        while (SystemClock.elapsedRealtime() < end) {
            for (command in its.host.commands
                .toList()
                .drop(told)) {
                told += 1
                tell("asked: $command")
            }
            Thread.sleep(OFTEN)
        }
    }

    private fun argument(name: String): String =
        checkNotNull(InstrumentationRegistry.getArguments().getString(name)) { "it names no $name" }

    private companion object {
        const val OFTEN = 200L
        val RUNNER: String = RunnerToTry::class.java.simpleName
    }
}

/** Starts the app over a [HostToTry]. The tests' manifest names it beside the usual one. */
class RunnerToTry : AndroidJUnitRunner() {
    override fun newApplication(
        loader: ClassLoader,
        name: String,
        context: Context,
    ): Application = Instrumentation.newApplication(AppToTry::class.java, context)
}

/**
 * The app itself, but for where its links lead. It takes the phone to be online, as nothing of it goes
 * further than here, and it would rest its links otherwise.
 */
internal class AppToTry :
    SwarmedApp(load = ::rustToTry, networks = { Networks { MutableStateFlow(Network.There(1)) } }) {
    /** Not before Rust has loaded. */
    val host: HostToTry get() = checkNotNull(made)

    companion object {
        /** There is one app in a process, and it takes what loads Rust before it is there itself. */
        @Volatile
        private var made: HostToTry? = null

        private fun rustToTry(context: Context): Loaded {
            val folder = InstrumentationRegistry.getArguments().getString("ui")
            val host = HostToTry(File(checkNotNull(folder) { "the run names no folder" }))
            made = host
            val real = loadRust(context)
            return if (real is Loaded.Ready) Loaded.Ready(RustToTry(real.rust, host)) else real
        }
    }
}
