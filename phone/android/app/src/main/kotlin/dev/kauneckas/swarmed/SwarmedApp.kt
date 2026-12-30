package dev.kauneckas.swarmed

import android.app.Application
import android.content.Context
import android.os.Build
import android.text.format.DateFormat
import android.util.Log
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.Phones
import dev.kauneckas.swarmed.list.HostList
import dev.kauneckas.swarmed.lock.AppLock
import dev.kauneckas.swarmed.page.AndroidWeb
import dev.kauneckas.swarmed.page.Bridge
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.page.PageFiles
import dev.kauneckas.swarmed.page.TakenPhotos
import dev.kauneckas.swarmed.page.Web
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
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

/**
 * What the app has once Rust is there: the hosts, what pairs with one, their pages and their list. The
 * lock is there before that, and is among them for the screens that say how it stands.
 */
class Running(
    val hosts: Hosts,
    val pairer: Pairer,
    val pages: HostPages,
    val list: HostList,
    val lock: AppLock,
)

/**
 * The app itself, which Android makes once for each of its processes, before any screen.
 *
 * So it owns what there may be only one of: the Rust side, the phones that hosts know it as, the
 * pairing that goes on, the files of the hosts' pages and the bridge to them, and the lock. For that to
 * stay one, no part of the app ever names a process of its own in the manifest.
 */
open class SwarmedApp(
    private val load: (Context) -> Loaded = ::loadRust,
    /** Where it loads: it reads the library from the disk, and the first screen does not wait. */
    private val besideTheScreen: CoroutineDispatcher = Dispatchers.IO,
    private val hosts: (SwarmedApp, Rust) -> Hosts = SwarmedApp::keptHosts,
    private val scanner: (Context) -> CodeScanner = ::GoogleScanner,
    private val networks: (Context) -> Networks = ::AndroidNetworks,
    private val locks: (SwarmedApp) -> AppLock = SwarmedApp::ownLock,
) : Application() {
    private val loaded = MutableStateFlow<Loaded?>(null)
    private val runs = MutableStateFlow<Running?>(null)
    private val screens = MutableStateFlow(0)

    /** The Rust side, or null as long as it loads. */
    val rust: StateFlow<Loaded?> = loaded.asStateFlow()

    /** What the screens draw, or null as long as Rust loads, and for good if it does not. */
    val running: StateFlow<Running?> = runs.asStateFlow()

    /** Android's WebView, for the hosts' pages. */
    open val web: Web by lazy { AndroidWeb(this) }

    /** Whether whoever holds the phone may see and use the app. */
    val lock: AppLock by lazy { locks(this) }

    /** Whether the user has the app before them. */
    val inFront: Flow<Boolean> = screens.map { it > 0 }

    /** The network, and when the app looks after its links. */
    internal val watch: Watch by lazy { Watch(inFront, networks(this), onTheScreen()) }

    /** The version of the app, as Android has it. */
    val version: String by lazy {
        packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()
    }

    override fun onCreate() {
        super.onCreate()
        CoroutineScope(besideTheScreen).launch {
            // Before there is a page, which could have the user take another.
            TakenPhotos(this@SwarmedApp).allGo()
            val came = load(this@SwarmedApp)
            when (came) {
                is Loaded.Ready -> runs.value = run(came.rust)
                is Loaded.Failed -> Log.e("Swarmed", "The Rust side did not load", came.why)
            }
            loaded.value = came
        }
    }

    /** Told by each screen as it comes before the user, and with -1 as it goes. */
    fun screensInFront(more: Int) {
        if (more > 0) TakenPhotos(this).overGo()
        screens.update { it + more }
    }

    private fun run(rust: Rust): Running {
        val kept = hosts(this, rust)
        val pairer =
            Pairer(
                rust = rust,
                hosts = kept,
                scanner = scanner(this),
                watch = watch,
                model = Build.MODEL,
                scope = onTheScreen(),
            )
        val pages = pagesOf(kept)
        val list = HostList(kept, pages, onTheScreen(), rust::fit)
        return Running(kept, pairer, pages, list, lock)
    }

    private fun pagesOf(hosts: Hosts) =
        HostPages(
            hosts = hosts,
            files = files(),
            web = web,
            bridge = Bridge(version, watch.network, { DateFormat.is24HourFormat(this) }),
            watch = watch,
            scope = onTheScreen(),
        )

    private fun files() =
        PageFiles(
            // As the hosts, left out of every backup: what the user typed is in there.
            folder = File(noBackupFilesDir, "pages"),
            disk = besideTheScreen,
            safe = AndroidKeySafe(AndroidKeySafe.Key.Drafts),
            clock = System::currentTimeMillis,
        )

    /** On Android's main thread, for as long as the app runs. */
    private fun onTheScreen() = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private fun ownLock() = AppLock.of(this, besideTheScreen, onTheScreen())

    private fun keptHosts(rust: Rust): Hosts =
        KeptHosts(
            // Android takes nothing of this folder into a backup or to a new phone.
            directory = File(noBackupFilesDir, "hosts"),
            phones = Phones(rust, AndroidKeySafe(AndroidKeySafe.Key.Hosts), version),
            clock = System::currentTimeMillis,
            scope = CoroutineScope(SupervisorJob() + besideTheScreen),
            wanted = watch.wanted,
        )
}
