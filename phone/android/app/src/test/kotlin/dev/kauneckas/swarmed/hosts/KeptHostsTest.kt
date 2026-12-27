package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.minutes

/** What becomes of a host, its key and its link as the phone pairs, fails to, and starts anew. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class KeptHostsTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val folder get() = File(temporary.root, "hosts")
    private val safe = MadeUpSafe()
    private var now = 1_000.days.inWholeMilliseconds
    private val studio = MadeUpCode(1)
    private val mac = MadeUpCode(2)
    private val up = Standing.Up(Welcome("0.4.40", null), Way.Relay)
    private val revoked = Standing.Over(ReachFailed.NotPaired)

    /** The app from one start to the next, with a Rust side of its own. */
    private inner class Started(
        private val test: TestScope,
    ) {
        val rust = MadeUpRust()
        val hosts =
            KeptHosts(folder, safe, rust, appVersion = "1", { now }, test.backgroundScope)

        init {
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

    private fun started(does: suspend TestScope.(Started) -> Unit) = runTest { does(Started(this)) }

    private fun entries(): List<Entry> = HostFiles(folder).read()

    private fun MadeUpCode.kept(): Entry? = entries().find { it.id == HostId(host.id) }

    private fun Attempt.key(): ByteArray = (phone as MadeUpPhone).key

    private fun Entry.opens(sealed: ByteArray?): ByteArray? = safe.open(checkNotNull(sealed), id)

    @Test
    fun `shows nobody until a host said yes, and then that host and its link`() =
        started { app ->
            assertSame(Shown.Nobody, app.shown)
            val attempt = app.tries(studio)
            assertNull(attempt.known)
            attempt.numberCame("  Stu\u202edio\n")
            assertSame(Shown.Nobody, app.shown)
            assertEquals(EntryStands.Asked, studio.kept()?.stands)

            val host = (attempt.paired() as Saved.Yes).host
            assertEquals("Studio", host.name)
            assertEquals(HostColour.Blue, host.colour)
            assertEquals(Stands.Paired, host.stands)
            assertEquals(host.id, app.onHost.host.id)
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
            app.rust.links
                .single()
                .says(up)
            assertEquals(up, app.onHost.link.value)
        }

    @Test
    fun `shows that it loads until it knows better`() =
        runTest {
            val rust = MadeUpRust()
            val hosts = KeptHosts(folder, safe, rust, "1", { now }, backgroundScope)
            assertSame(Shown.Loading, hosts.shown.value)
            runCurrent()
            assertSame(Shown.Nobody, hosts.shown.value)
        }

    @Test
    fun `the key is on the disk, encrypted, before the code can be used`() =
        started { app ->
            val attempt = app.tries(studio)
            val entry = checkNotNull(studio.kept())
            assertArrayEquals(attempt.key(), entry.opens(entry.askedKey))
            assertNull(entry.key)
            assertEquals(studio.host.relays, entry.relays)
        }

    @Test
    fun `a key that cannot be kept leaves the code unused`() =
        started { app ->
            safe.seals = false
            assertSame(Ready.KeyNotKept, app.hosts.ready(studio))
            safe.seals = true
            folder.writeText("in the way")
            assertSame(Ready.KeyNotKept, app.hosts.ready(studio))
            assertEquals(emptyList<MadeUpPhone>(), app.rust.phones)
            app.rust.noKey = Broke("key.rs:1")
            assertEquals("key.rs:1", (app.hosts.ready(studio) as Ready.Bug).broke.place)
        }

    /** The yes may have been said while the app was gone. */
    @Test
    fun `the same key asks again after the app died, and finds out about the yes`() =
        runTest {
            val first = Started(this).tries(studio)
            first.numberCame("Studio")

            now += 6.days.inWholeMilliseconds
            val moved = MadeUpCode(1, "https://moved.example")
            val app = Started(this)
            assertSame(Shown.Nobody, app.shown)
            val again = app.tries(moved)
            assertArrayEquals(first.key(), again.key())
            assertNull(again.known)
            val host = (again.paired() as Saved.Yes).host
            assertEquals("the name is from before", "Studio", host.name)

            val entry = checkNotNull(studio.kept())
            assertArrayEquals(first.key(), entry.opens(entry.key))
            assertNull(entry.askedKey)
            assertEquals(moved.host.relays, entry.relays)
            assertEquals(
                moved.host.relays,
                app.rust.links
                    .single()
                    .host.relays,
            )
        }

    @Test
    fun `a try that nobody answered goes with the first start a week later`() =
        runTest {
            val first = Started(this).tries(studio)
            now += 7.days.inWholeMilliseconds
            Started(this)
            assertNotNull(studio.kept())
            // Another try begins the week anew.
            assertArrayEquals(first.key(), Started(this).tries(studio).key())
            now += 7.days.inWholeMilliseconds
            Started(this)
            assertNotNull(studio.kept())
            now += 1.minutes.inWholeMilliseconds
            val app = Started(this)
            assertNull(studio.kept())
            assertFalse(first.key().contentEquals(app.tries(studio).key()))
        }

    @Test
    fun `an unreadable key of a try goes without a word`() =
        runTest {
            val first = Started(this).tries(studio)
            safe.opens = false
            val again = Started(this).tries(studio)
            safe.opens = true
            assertFalse(first.key().contentEquals(again.key()))
            val entry = checkNotNull(studio.kept())
            assertArrayEquals(again.key(), entry.opens(entry.askedKey))
        }

    /** Every way in which a try can end, and whether a yes can still come of it. */
    private val endings: Map<PairFailed, Boolean> =
        mapOf(
            PairFailed.Used to false,
            PairFailed.Expired to false,
            PairFailed.Unanswered to false,
            PairFailed.Refused to false,
            PairFailed.Ended to false,
            PairFailed.NotKnown to true,
            PairFailed.VersionsDoNotFit(Side.App, "9.0.0") to true,
            PairFailed.NotReached(Unreached.Silent) to true,
            PairFailed.TryAgain to true,
            PairFailed.Stopped to true,
            Broke("pairing.rs:1") to true,
        )

    /** Does not compile once there is another, which [endings] then has to have as well. */
    private fun place(ending: PairFailed): Int =
        when (ending) {
            is PairFailed.Used -> 0
            is PairFailed.Expired -> 1
            is PairFailed.Unanswered -> 2
            is PairFailed.Refused -> 3
            is PairFailed.Ended -> 4
            is PairFailed.NotKnown -> 5
            is PairFailed.VersionsDoNotFit -> 6
            is PairFailed.NotReached -> 7
            is PairFailed.TryAgain -> 8
            is PairFailed.Stopped -> 9
            is Broke -> 10
        }

    @Test
    fun `a new host is kept after a failed try only while a yes may still come`() {
        assertEquals((0..10).toList(), endings.keys.map(::place))
        for ((ending, mayCome) in endings) {
            started { app ->
                val attempt = app.tries(studio)
                attempt.failed(ending)
                assertEquals("$ending", mayCome, studio.kept() != null)
                assertSame(Shown.Nobody, app.shown)
                assertEquals(
                    "it rests",
                    1,
                    app.rust.phones
                        .single()
                        .closed,
                )
                val again = app.tries(studio)
                assertEquals("$ending", mayCome, again.key().contentEquals(attempt.key()))
                assertEquals("$ending", mayCome, again.phone === attempt.phone)
                again.failed(PairFailed.Refused)
                assertNull(studio.kept())
            }
        }
    }

    @Test
    fun `no ending changes a host that is paired, and its link is kept again`() {
        for (ending in endings.keys) {
            started { app ->
                app.pairs(studio)
                val before = studio.kept()?.written()
                val attempt = app.tries(MadeUpCode(1, "https://moved.example"))
                assertEquals("Studio", attempt.known?.name)
                attempt.phone.pair(studio, "a phone")
                assertEquals(Standing.Stopped, app.onHost.link.value)
                attempt.numberCame("Another name")
                attempt.failed(ending)
                assertEquals("$ending", before, studio.kept()?.written())
                app.rust.links
                    .single()
                    .says(up)
                assertEquals("$ending", up, app.onHost.link.value)
                assertEquals("one phone for one host", 1, app.rust.phones.size)
                studio.forget()
            }
        }
    }

    @Test
    fun `no ending changes a host whose key cannot be read`() {
        for ((ending, mayCome) in endings) {
            started { first ->
                first.pairs(studio)
                val old = checkNotNull(studio.kept())
                safe.opens = false
                val app = Started(this)
                assertEquals("Studio", (app.shown as Shown.KeyUnreadable).host.name)

                val attempt = app.tries(studio)
                assertEquals("Studio", attempt.known?.name)
                assertArrayEquals("the old one stays", old.key, studio.kept()?.key)
                attempt.failed(ending)
                val entry = checkNotNull(studio.kept())
                assertArrayEquals("$ending", old.key, entry.key)
                assertEquals(EntryStands.Paired, entry.stands)
                assertEquals("$ending", mayCome, entry.askedKey != null)
                assertTrue(app.shown is Shown.KeyUnreadable)

                safe.opens = true
                app.hosts.tryAgain()
                assertArrayEquals(
                    old.opens(old.key),
                    app.rust.phones
                        .last()
                        .key,
                )
                assertEquals(1, app.rust.links.size)
                studio.forget()
            }
        }
    }

    /** A later version of the app wrote it, and the user went back to this one. */
    @Test
    fun `a failed try leaves a host's file that this version cannot read`() {
        for ((ending, mayCome) in endings) {
            started { first ->
                first.pairs(studio)
                val later = File(folder, folder.fileOf(studio))
                later.writeText(later.readText().replace("\"format\":1", "\"format\":2"))
                val before = later.readText()

                val attempt = Started(this).tries(studio)
                assertNull(attempt.known)
                attempt.numberCame("Studio")
                val app = Started(this)
                assertSame("the app died in between", Shown.Nobody, app.shown)
                val again = app.tries(studio)
                assertArrayEquals(attempt.key(), again.key())
                again.failed(ending)
                assertEquals("$ending", mayCome, studio.kept() != null)
                now += 8.days.inWholeMilliseconds
                Started(this)
                assertEquals("$ending", before, later.readText())
                assertEquals(1, folder.list()?.size)
                studio.forget()
            }
        }
    }

    @Test
    fun `a yes puts the new key in the place of one that cannot be read`() =
        started { first ->
            val host = first.pairs(studio)
            first.hosts.describe(host.id, "My Mac", HostColour.Berry)
            safe.opens = false
            val app = Started(this)
            val attempt = app.tries(studio)
            attempt.numberCame("Studio")
            safe.opens = true
            val again = (attempt.paired() as Saved.Yes).host
            assertEquals("My Mac", again.name)
            assertEquals(HostColour.Berry, again.colour)
            val entry = checkNotNull(studio.kept())
            assertArrayEquals(attempt.key(), entry.opens(entry.key))
            assertNull(entry.askedKey)
            assertEquals(1, app.rust.links.size)
        }

    @Test
    fun `reads the key again when told to, and not under a try with a new one`() =
        started { first ->
            first.pairs(studio)
            safe.opens = false
            val app = Started(this)
            app.hosts.tryAgain()
            assertTrue(app.shown is Shown.KeyUnreadable)
            val attempt = app.tries(studio)
            safe.opens = true
            app.hosts.tryAgain()
            assertEquals("the try goes on", 0, (attempt.phone as MadeUpPhone).closed)
            attempt.failed(PairFailed.Stopped)
            assertTrue("it is tried again by itself then", app.shown is Shown.OnHost)
        }

    @Test
    fun `makes a new link when told to, and not under a try`() =
        started { app ->
            app.pairs(studio)
            val tooOld = Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.1.0"))
            for (ending in listOf(tooOld, Broke("kept.rs:1"))) {
                app.rust.links
                    .single()
                    .says(ending)
                assertEquals(ending, app.onHost.link.value)
                app.hosts.tryAgain()
                assertEquals(Standing.Reaching(null), app.onHost.link.value)
                assertEquals("Studio", app.onHost.host.name)
            }

            val attempt = app.tries(studio)
            val link = app.rust.links.single()
            link.says(tooOld)
            app.hosts.tryAgain()
            assertSame(link, app.rust.links.single())
            assertEquals(tooOld, app.onHost.link.value)
            attempt.failed(PairFailed.Stopped)
            assertEquals(
                "it is made by itself then",
                Standing.Reaching(null),
                app.onHost.link.value,
            )
            assertEquals("all by the one phone", 1, app.rust.phones.size)
        }

    @Test
    fun `there is nothing to try again while no host is shown`() =
        started { app ->
            app.hosts.tryAgain()
            assertSame(Shown.Nobody, app.shown)
            app.tries(studio)
            app.hosts.tryAgain()
            assertSame(Shown.Nobody, app.shown)
        }

    @Test
    fun `a host that knows the phone already is found at the relays of the code`() =
        started { app ->
            app.pairs(studio)
            val moved = MadeUpCode(1, "https://moved.example", "https://more.example")
            val attempt = app.tries(moved)
            assertSame(app.rust.phones.single(), attempt.phone)
            assertTrue(attempt.paired() is Saved.Yes)
            assertEquals(moved.host.relays, studio.kept()?.relays)
            assertEquals(
                moved.host.relays,
                app.rust.links
                    .single()
                    .host.relays,
            )
        }

    @Test
    fun `there is one link, to the host that was paired last`() =
        started { app ->
            app.pairs(studio)
            app.rust.links
                .single()
                .says(up)

            val attempt = app.tries(mac)
            assertEquals("a try leaves the link alone", up, app.onHost.link.value)
            assertNotSame(app.rust.phones[0], attempt.phone)
            attempt.failed(PairFailed.NotKnown)
            assertEquals(up, app.onHost.link.value)
            assertEquals(0, app.rust.phones[0].closed)

            val second = app.pairs(mac, "Mac")
            assertEquals(HostColour.Green, second.colour)
            assertEquals("Mac", app.onHost.host.name)
            assertArrayEquals(
                mac.host.id,
                app.rust.links
                    .single()
                    .host.id,
            )
            assertEquals("the first one rests", 1, app.rust.phones[0].closed)

            assertEquals("Mac", Started(this).onHost.host.name)
            assertEquals("Studio", app.pairs(studio, "").name)
            assertEquals("Studio", Started(this).onHost.host.name)
        }

    @Test
    fun `a yes that cannot be saved is found out about by the same code`() =
        started { app ->
            app.pairs(mac, "Mac")
            val attempt = app.tries(studio)
            attempt.numberCame("Studio")
            val inTheWay = File(folder, folder.fileOf(studio) + ".new/x").apply { mkdirs() }
            assertSame(Saved.Not, attempt.paired())
            assertEquals("Mac", app.onHost.host.name)
            assertEquals(1, app.rust.links.size)
            inTheWay.parentFile?.deleteRecursively()
            assertEquals(EntryStands.Asked, studio.kept()?.stands)

            val again = app.tries(studio)
            assertSame(attempt.phone, again.phone)
            assertEquals("Studio", (again.paired() as Saved.Yes).host.name)
        }

    @Test
    fun `a host that says not paired stays, and is not called at the next start`() =
        started { app ->
            app.pairs(studio)
            app.rust.links
                .single()
                .says(revoked)
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertEquals(revoked, app.onHost.link.value)
            assertEquals(
                1,
                app.rust.phones
                    .single()
                    .closed,
            )

            val next = Started(this)
            assertEquals(Stands.NotPaired, next.onHost.host.stands)
            assertEquals(revoked, next.onHost.link.value)
            assertEquals(emptyList<MadeUpPhone>(), next.rust.phones)

            val attempt = next.tries(studio)
            assertEquals(Stands.NotPaired, attempt.known?.stands)
            attempt.failed(PairFailed.Refused)
            assertEquals(EntryStands.Unpaired, studio.kept()?.stands)
            assertEquals(Stands.NotPaired, next.onHost.host.stands)
            assertEquals("Studio", next.pairs(studio, "Other").name)
            assertEquals(Stands.Paired, next.onHost.host.stands)
        }

    /** The host's user revokes the phone just as it begins to pair with that host again. */
    @Test
    fun `not paired is shown under a try, which goes on with its phone`() {
        for (yes in listOf(false, true)) {
            started { app ->
                app.pairs(studio)
                val attempt = app.tries(studio)
                app.rust.links
                    .single()
                    .says(revoked)
                assertEquals(Stands.NotPaired, app.onHost.host.stands)
                assertEquals(EntryStands.Unpaired, studio.kept()?.stands)
                val phone = app.rust.phones.single()
                assertEquals("the try has it", 0, phone.closed)

                if (yes) attempt.paired() else attempt.failed(PairFailed.Refused)
                val stands = if (yes) Stands.Paired else Stands.NotPaired
                assertEquals(stands, app.onHost.host.stands)
                assertEquals("it rests once nobody needs it", if (yes) 0 else 1, phone.closed)
                studio.forget()
            }
        }
    }

    /** The word comes over the old link just as the host's user says yes to a new try. */
    @Test
    fun `not paired over a link that is gone changes nothing`() =
        started { app ->
            app.pairs(studio)
            val old = app.rust.links.single()
            val attempt = app.tries(studio)
            attempt.paired()
            old.says(revoked)
            assertEquals(Stands.Paired, app.onHost.host.stands)
            assertEquals(EntryStands.Paired, studio.kept()?.stands)
        }

    @Test
    fun `a try that another with the same host took over ends without a trace`() =
        started { app ->
            val first = app.tries(studio)
            val second = app.tries(studio)
            assertSame(first.phone, second.phone)
            first.failed(PairFailed.Refused)
            assertNotNull(studio.kept())
            assertEquals(0, (second.phone as MadeUpPhone).closed)
            assertTrue(second.paired() is Saved.Yes)
        }

    @Test
    fun `a host is called and coloured as the user says`() =
        started { app ->
            val host = app.pairs(studio)
            val link = app.onHost.link
            val saved = app.hosts.describe(host.id, " My\nMac ", HostColour.Berry)
            assertEquals("My Mac", (saved as Saved.Yes).host.name)
            assertEquals("My Mac", app.onHost.host.name)
            assertEquals(HostColour.Berry, app.onHost.host.colour)
            assertSame("its link goes on", link, app.onHost.link)
            assertEquals(HostColour.Berry, Started(this).onHost.host.colour)

            app.tries(mac)
            val asked = app.hosts.describe(HostId(mac.host.id), "Mac", HostColour.Blue)
            assertSame("it is not paired", Saved.Not, asked)
        }

    @Test
    fun `each host has a colour of its own while there is one`() =
        started { app ->
            val colours = (1..7).map { app.pairs(MadeUpCode(it)).colour }
            assertEquals(HostColour.entries, colours.take(5))
            assertEquals(HostColour.entries.take(2), colours.drop(5))
        }

    @Test
    fun `a host that is found nowhere any more is shown without a link`() =
        started { app ->
            app.pairs(studio)
            HostFiles(folder).write(checkNotNull(studio.kept()).with(relays = emptyList()))
            val shown = Started(this).onHost
            val nowhere = ReachFailed.NotReached(Unreached.NoAnswer)
            assertEquals(Standing.Over(nowhere), shown.link.value)
        }

    @Test
    fun `no text says anything of a host`() =
        started { app ->
            val attempt = app.tries(studio)
            attempt.numberCame("Studio")
            val texts = "$attempt ${attempt.known} ${attempt.paired()} ${app.shown} ${app.hosts}"
            for (part in listOf("Studio", "relay", "example")) assertFalse(part in texts)
        }

    private fun MadeUpCode.forget() = HostFiles(folder).delete(HostId(host.id))

    private fun Entry.with(relays: List<String>): Entry = paired(checkNotNull(key), relays, shown)

    private fun File.fileOf(code: MadeUpCode): String =
        listFiles().orEmpty().single { Entry.read(it.readText()).id == HostId(code.host.id) }.name
}
