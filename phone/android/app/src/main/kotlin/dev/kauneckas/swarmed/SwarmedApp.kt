package dev.kauneckas.swarmed

import android.app.Application
import android.content.Context
import android.os.Build
import android.util.Log
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.pairing.CodeScanner
import dev.kauneckas.swarmed.pairing.GoogleScanner
import dev.kauneckas.swarmed.pairing.Pairer
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.loadRust
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

/** What the app has once Rust is there: the hosts, and what pairs with one. */
class Running(
    val hosts: Hosts,
    val pairer: Pairer,
)

/**
 * The app itself, which Android makes once for each of its processes, before any screen.
 *
 * So it owns what there may be only one of: the Rust side, the phones that hosts know it as, and the
 * pairing that goes on. For that to stay one, no part of the app ever names a process of its own in
 * the manifest.
 */
open class SwarmedApp(
    private val load: (Context) -> Loaded = ::loadRust,
    /** Where it loads: it reads the library from the disk, and the first screen does not wait. */
    private val besideTheScreen: CoroutineDispatcher = Dispatchers.IO,
    private val hosts: (SwarmedApp, Rust) -> Hosts = SwarmedApp::keptHosts,
    private val scanner: (Context) -> CodeScanner = ::GoogleScanner,
) : Application() {
    private val loaded = MutableStateFlow<Loaded?>(null)
    private val runs = MutableStateFlow<Running?>(null)
    private val screens = MutableStateFlow(0)

    /** The Rust side, or null as long as it loads. */
    val rust: StateFlow<Loaded?> = loaded.asStateFlow()

    /** What the screens draw, or null as long as Rust loads, and for good if it does not. */
    val running: StateFlow<Running?> = runs.asStateFlow()

    /** The version of the app, as Android has it. */
    val version: String by lazy {
        packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()
    }

    override fun onCreate() {
        super.onCreate()
        CoroutineScope(besideTheScreen).launch {
            val came = load(this@SwarmedApp)
            when (came) {
                is Loaded.Ready -> runs.value = run(came.rust)
                is Loaded.Failed -> Log.e("Swarmed", "The Rust side did not load", came.why)
            }
            loaded.value = came
        }
    }

    /** Told by each screen as it comes before the user, and with -1 as it goes. */
    fun screensInFront(more: Int) = screens.update { it + more }

    private fun run(rust: Rust): Running {
        val kept = hosts(this, rust)
        val pairer =
            Pairer(
                rust = rust,
                hosts = kept,
                scanner = scanner(this),
                inFront = screens.map { it > 0 },
                model = Build.MODEL,
                scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
            )
        return Running(kept, pairer)
    }

    private fun keptHosts(rust: Rust): Hosts =
        KeptHosts(
            // Android takes nothing of this folder into a backup or to a new phone.
            directory = File(noBackupFilesDir, "hosts"),
            safe = AndroidKeySafe(),
            rust = rust,
            appVersion = version,
            clock = System::currentTimeMillis,
            scope = CoroutineScope(SupervisorJob() + besideTheScreen),
        )
}
