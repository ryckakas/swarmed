package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.rules.TemporaryFolder
import java.io.File
import kotlin.time.Duration.Companion.days

/** What the tests of [KeptHosts] share: a folder, some hosts, and the app from start to start. */
@OptIn(ExperimentalCoroutinesApi::class)
open class StartsHosts {
    @get:Rule
    val temporary = TemporaryFolder()

    internal val folder get() = File(temporary.root, "hosts")
    internal val safe = MadeUpSafe()

    /** For where the hosts' pushes go. */
    internal val forNotices = MadeUpSafe()
    internal var now = 1_000.days.inWholeMilliseconds

    /** That the user has the app before them, on a phone that is online. */
    internal val wanted = MutableStateFlow(Wanted(isUp = true, times = 1, visits = 1))
    internal val studio = MadeUpCode(1)
    internal val mac = MadeUpCode(2)
    internal val up = Standing.Up(Welcome("0.4.40", listOf(1u), null), Way.Relay)
    internal val revoked = Standing.Over(ReachFailed.NotPaired)

    /** The app from one start to the next, with a Rust side of its own. */
    internal inner class Started(
        private val test: TestScope,
    ) {
        val rust = MadeUpRust()
        val hosts =
            KeptHosts(
                folder,
                Phones(rust, safe, "1"),
                { now },
                test.backgroundScope,
                wanted,
                forNotices,
            )

        init {
            apps += this
            test.runCurrent()
        }

        val shown: Shown
            get() {
                test.runCurrent()
                return hosts.shown.value
            }

        val onHost get() = shown as Shown.OnHost

        suspend fun tries(code: MadeUpCode): Attempt {
            val ready = hosts.ready(code)
            return (ready as Ready.Go).attempt
        }

        /** Pairs with the host as [name], from the code to the yes. */
        suspend fun pairs(
            code: MadeUpCode,
            name: String = "Studio",
        ): KnownHost {
            val attempt = tries(code)
            attempt.phone.pair(code, "a phone")
            attempt.numberCame(name)
            return (attempt.paired() as Saved.Yes).host
        }
    }

    /** The user turned on the notices of this host, which sends them to the instance of this [name]. */
    internal suspend fun Hosts.hasNotices(
        code: MadeUpCode,
        name: String,
    ) {
        val address = PushAddress("the way here", "for them", "for this phone")
        val place = Place(Instance(name, "a key"), address).taken(emptySet())
        val disk = notices.all().getValue(code.id())
        assertTrue(disk.change { it.turned(isOn = true).with(place = place) })
    }

    /** Every app that a test started, of which each holds that no key was in use twice. */
    private val apps = mutableListOf<Started>()

    @After
    fun `no phone was there twice with one key`() {
        for (app in apps) assertTrue("${app.rust.calls}", app.rust.mostWithOneKey <= 1)
    }

    internal fun started(does: suspend TestScope.(Started) -> Unit) =
        runTest { does(Started(this)) }

    internal fun entries(): List<Entry> = HostFiles(folder).read()

    internal fun MadeUpCode.id() = HostId(host.id)

    internal fun MadeUpCode.kept(): Entry? = entries().find { it.id == HostId(host.id) }

    internal fun Attempt.key(): ByteArray = (phone as MadeUpPhone).key

    internal fun Entry.opens(sealed: ByteArray?): ByteArray? =
        safe.open(checkNotNull(sealed), id.bytes())

    internal fun MadeUpCode.forget() = HostFiles(folder).delete(HostId(host.id))

    /** Has the disk take nothing of the host until it is [freed], as a full one. */
    internal fun MadeUpCode.blocked(): File =
        File(folder, folder.fileOf(this) + ".new/x").apply { mkdirs() }

    internal fun File.freed() = checkNotNull(parentFile).deleteRecursively()

    internal fun File.fileOf(code: MadeUpCode): String =
        listFiles().orEmpty().single { Entry.read(it.readText()).id == HostId(code.host.id) }.name
}
