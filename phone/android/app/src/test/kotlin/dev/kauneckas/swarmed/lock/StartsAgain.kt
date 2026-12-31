package dev.kauneckas.swarmed.lock

import android.os.Looper
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.Networks
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.MadeUpRust
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.hosts.Phones
import dev.kauneckas.swarmed.notices.ScriptedPushes
import dev.kauneckas.swarmed.page.ScriptedWeb
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.share.Others
import dev.kauneckas.swarmed.share.OthersFiles
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.onStart
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowBiometricPrompt
import java.io.File

/**
 * The app as it is, with the hosts and the pages that are on the phone, and its lock on. The Rust side,
 * WebView and the network are made up.
 *
 * It begins as the test says so ([starts]), which can put on the phone before what an earlier start left.
 */
internal class StartsAgain(
    val madeUp: MadeUpRust = MadeUpRust(),
    override val web: ScriptedWeb = ScriptedWeb(),
    val locked: LockedPhone = LockedPhone(isOn = true),
    private val networks: WatchedNetworks = WatchedNetworks(),
    private val beside: Beside = Beside().apply { isHeldUp = true },
) : SwarmedApp(
        load = { Loaded.Ready(madeUp) },
        besideTheScreen = beside,
        hosts = { app, made ->
            KeptHosts(
                directory = File(app.noBackupFilesDir, "hosts"),
                phones = Phones(made, MadeUpSafe(), "1"),
                clock = System::currentTimeMillis,
                scope = CoroutineScope(SupervisorJob() + beside),
                wanted = app.watch.wanted,
                forNotices = MadeUpSafe(),
            )
        },
        networks = { networks },
        locks = locked::lock,
    ) {
    /** How often the app had Android tell it of the network. */
    val networksWatched get() = networks.count

    val hosts get() = checkNotNull(running.value).hosts
    val google = ScriptedPushes()
    override val shares by lazy { sharesOver(MadeUpSafe(), OthersFiles(this) { Others.open() }) }

    init {
        pushes = google
    }

    fun starts() {
        beside.isHeldUp = false
    }

    /** From now on the disk is not on the thread of whoever asks it, but on one of [threads]. */
    fun hasThreads(threads: CoroutineDispatcher = Dispatchers.IO) {
        beside.threads = threads
    }
}

/** A phone that is online, and counts who asks. */
internal class WatchedNetworks : Networks {
    var count = 0
        private set

    override fun watch() = MutableStateFlow<Network>(Network.There(1)).onStart { count++ }
}

/** The user shows Android who they are, in the dialog that it has open over the app. */
internal fun provesInTheDialog() {
    checkNotNull(ShadowBiometricPrompt.getCurrentPrompt()) { "Android was not asked" }
    ShadowBiometricPrompt.authenticateCurrentSessionSuccessfully()
    shadowOf(Looper.getMainLooper()).idle()
}
