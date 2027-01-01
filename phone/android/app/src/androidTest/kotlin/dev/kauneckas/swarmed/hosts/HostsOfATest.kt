package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import java.io.File
import kotlin.time.Duration.Companion.seconds

/** The host that nobody is. Its hash stands in phone/device-test.sh too. */
val NOBODY = HostId(ByteArray(32) { if (it == 0) 0x58 else 0x66 })

/** A code of [NOBODY], at a relay where nothing listens. */
class CodeOfNobody(
    rust: Rust,
) : Code() {
    override val host =
        (rust.host(NOBODY.bytes(), listOf("https://127.0.0.1:1/")) as HostRead.Found).host
}

/** The hosts as the app keeps them, in a [folder] beside its own, which a test leaves alone. */
class HostsOfATest(
    app: SwarmedApp,
) {
    val folder = File(app.noBackupFilesDir, "hosts-of-a-test")
    private val scope = CoroutineScope(SupervisorJob())

    /** As a new start of the app has them, with nothing of the one before but the files. */
    fun start(rust: Rust): Hosts =
        KeptHosts(
            directory = folder,
            phones = Phones(rust, AndroidKeySafe(AndroidKeySafe.Key.Hosts), "0.1.0"),
            clock = System::currentTimeMillis,
            scope = scope,
            wanted = MutableStateFlow(Wanted(isUp = true)),
            forNotices = AndroidKeySafe(AndroidKeySafe.Key.Notices),
        )

    /** The same once the phone is paired with [NOBODY], which calls itself [name]. */
    suspend fun paired(
        rust: Rust,
        name: String,
    ): Hosts {
        val hosts = start(rust)
        val attempt = (hosts.ready(CodeOfNobody(rust)) as Ready.Go).attempt
        attempt.numberCame(name)
        check(attempt.paired() is Saved.Yes) { "the phone is not paired" }
        return hosts
    }

    fun end() {
        scope.cancel()
        folder.deleteRecursively()
    }
}

/** Pairs the app itself with [NOBODY], which calls itself Studio. Nobody else may be paired with it. */
suspend fun SwarmedApp.pairsWithNobody(): Hosts {
    val hosts = running.filterNotNull().first().hosts
    val attempt = (hosts.ready(CodeOfNobody(loadedRust())) as Ready.Go).attempt
    check(hosts.all.value.all { it.id == NOBODY }) { "the app is paired with somebody's host" }
    attempt.numberCame("Studio")
    check(attempt.paired() is Saved.Yes) { "the phone is not paired" }
    return hosts
}

/** Rust, once the app has it. */
suspend fun SwarmedApp.loadedRust(): Rust = (rust.filterNotNull().first() as Loaded.Ready).rust

/** Runs [test], which fails if it takes too long. */
fun soon(test: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(60.seconds, test) }
