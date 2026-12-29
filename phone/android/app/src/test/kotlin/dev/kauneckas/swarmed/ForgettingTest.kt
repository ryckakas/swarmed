package dev.kauneckas.swarmed

import android.app.Application
import dev.kauneckas.swarmed.hosts.Entry
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.MadeUpLink
import dev.kauneckas.swarmed.hosts.MadeUpRust
import dev.kauneckas.swarmed.hosts.Phones
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.StartsHosts
import dev.kauneckas.swarmed.hosts.everyAskFailed
import dev.kauneckas.swarmed.hosts.everyCameOf
import dev.kauneckas.swarmed.hosts.everyPairFailed
import dev.kauneckas.swarmed.hosts.everyStanding
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.page.MadeUpUi
import dev.kauneckas.swarmed.page.PRESS
import dev.kauneckas.swarmed.page.PageFiles
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.ScriptedPage
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.page.ScriptedWeb
import dev.kauneckas.swarmed.page.said
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import java.util.Base64
import kotlin.coroutines.CoroutineContext
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * That "not paired" over the link that is kept has the phone forget all of the host but how the user
 * knows it, whenever the app may be killed, and that nothing else ever does.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class ForgettingTest : StartsHosts() {
    private val ui = MadeUpUi("one")

    /** All that is on the phone: the files of the app, and the profiles that WebView has. */
    private class Phone(
        val root: File,
        val profiles: MutableMap<String, String>,
    )

    /** The app over [phone], from one start until it is killed. */
    private inner class Running(
        private val test: TestScope,
        val phone: Phone,
        /** Another each time, as the app has: what goes from one to the next can be killed between. */
        private val beside: () -> CoroutineDispatcher,
    ) {
        val root get() = phone.root
        val rust = MadeUpRust()
        val web = ScriptedWeb(phone.profiles)
        val hosts =
            KeptHosts(File(root, "hosts"), Phones(rust, safe, "1"), { now }, scope(), wanted)
        val pages =
            HostPages(
                hosts,
                PageFiles(File(root, "pages"), beside()),
                web,
                madeUpBridge(StandardTestDispatcher(test.testScheduler)),
                MadeUpWatch(test.backgroundScope).watch,
                scope(),
            )

        init {
            // As the screens do it.
            test.backgroundScope.launch {
                pages.alive.map { it.shown }.distinctUntilChanged().collectLatest { page ->
                    val screen = RuntimeEnvironment.getApplication()
                    page?.sight?.map { it.isLoaded }?.distinctUntilChanged()?.collectLatest {
                        if (it) PageOnScreen(page, web, flowOf(true)).run(screen)
                    }
                }
            }
            test.runCurrent()
        }

        private fun scope() = CoroutineScope(test.backgroundScope.coroutineContext + beside())

        val link: MadeUpLink get() = rust.links.single()
        val view: ScriptedView get() = web.opened.last()
        val onHost get() = hosts.shown.value as Shown.OnHost

        fun says(standing: Standing) {
            link.says(standing)
            test.runCurrent()
        }

        /** The host is there and hands out its UI. */
        fun comes() {
            link.answers = { request ->
                when (val what = request.what) {
                    is Request.What.File -> Asked.Answered(ui.answers(what.path))
                    else -> said("null")
                }
            }
            says(ui.up)
            test.runCurrent()
        }

        suspend fun pairs() {
            val attempt = (hosts.ready(studio) as Ready.Go).attempt
            attempt.numberCame("Studio")
            assertTrue(attempt.paired() is Saved.Yes)
            test.runCurrent()
        }

        /** The page is on the screen, has kept something, and has the app keep the user's look. */
        fun draws() {
            view.draws()
            view.says(look("dark"))
            web.profiles[view.profile] = "a draft"
            test.runCurrent()
        }

        /** The look that the next page would have. */
        fun look(): String? =
            pages.alive.value.shown
                ?.ui
                ?.look
                ?.now
                ?.value
                ?.text
    }

    private fun look(text: String) = """{"type":"look","text":"$text","background":"#1a1420"}"""

    private fun Phone.look() = File(root, "pages/${id()}/look")

    private fun TestScope.start(
        phone: Phone = Phone(File(temporary.root, "phone"), mutableMapOf()),
        beside: () -> CoroutineDispatcher = { StandardTestDispatcher(testScheduler) },
    ) = Running(this, phone, beside)

    /** The app with a host that is paired, and with all that there ever is of one on the phone. */
    private suspend fun TestScope.paired(root: String = "phone"): Running {
        val app = start(Phone(File(temporary.root, root), mutableMapOf()))
        app.pairs()
        app.comes()
        app.draws()
        return app
    }

    private fun Phone.copy(name: String): Phone {
        val copy = File(temporary.root, name)
        root.copyRecursively(copy)
        return Phone(copy, profiles.toMutableMap())
    }

    /** What is in each file, whatever its name, and what is in WebView's profiles. */
    private fun Phone.all(): Map<String, String> =
        root
            .walk()
            .filter(File::isFile)
            .associate { it.relativeTo(root).path to String(it.readBytes(), Charsets.ISO_8859_1) }
            .plus(profiles.mapKeys { (name, _) -> "profile $name" })

    private fun Phone.assertForgotten(
        why: String,
        shown: Int = 1,
    ) {
        assertEquals("$why: the profiles", emptyMap<String, String>(), profiles)
        val left =
            root
                .walk()
                .filter { it != root }
                .map { it.relativeTo(root).path }
                .toList()
        val file = "hosts/${id()}.json"
        assertEquals("$why: the files", setOf("hosts", "pages", file), left.toSet())
        val fields = JSONObject(File(root, file).readText())
        val all = fields.keys().asSequence().associateWith { "${fields.get(it)}" }
        val stays =
            mapOf(
                "format" to "1",
                "id" to Base64.getEncoder().encodeToString(studio.host.id),
                "relays" to "[]",
                "name" to "Studio",
                "colour" to "blue",
                "stands" to "unpaired",
                "shown" to "$shown",
            )
        assertEquals("$why: the host", stays, all)
    }

    private fun id() =
        PageFiles.nameOf(
            dev.kauneckas.swarmed.hosts
                .HostId(studio.host.id),
        )

    /** Runs what is given to [inner], and calls [ran] after each. */
    private class After(
        private val inner: CoroutineDispatcher,
        private val ran: () -> Unit,
    ) : CoroutineDispatcher() {
        override fun dispatch(
            context: CoroutineContext,
            block: Runnable,
        ) = inner.dispatch(context) {
            block.run()
            ran()
        }
    }

    /** How the phone is after each step of [does] that changed it, and before the first. */
    private suspend fun TestScope.moments(
        phone: Phone,
        name: String,
        does: suspend (Running) -> Unit,
    ): List<Phone> {
        val moments = mutableListOf(phone.copy("$name-0"))
        val looks = {
            if (phone.all() != moments.last().all()) moments += phone.copy("$name-${moments.size}")
        }
        does(start(phone) { After(StandardTestDispatcher(testScheduler), looks) })
        looks()
        return moments
    }

    /** What an app leaves that is killed while it deletes the UI: one file after the other goes. */
    private fun Phone.halfDeleted(name: String): List<Phone> {
        val files = File(root, "pages").walkBottomUp().toList()
        return files.indices.map { count ->
            copy("$name-half-$count").also { half ->
                val gone = files.take(count).map { it.toRelativeString(root) }
                gone.forEach { File(half.root, it).delete() }
            }
        }
    }

    @Test
    fun `not paired leaves what the user calls the host, and the profile until the next start`() =
        runTest {
            val app = paired()
            val phone = app.rust.phones.single()
            val page = app.view
            app.says(revoked)
            assertTrue("the page is closed", page.isClosed)
            assertNull(app.pages.alive.value.shown)
            assertEquals(
                "what it kept is gone",
                listOf(""),
                app.web.profiles.values
                    .toList(),
            )
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertEquals(revoked, app.onHost.link.value)
            assertEquals(1, phone.closed)
            assertEquals(emptyList<File>(), File(app.root, "pages").listFiles().orEmpty().toList())

            app.pairs()
            assertNotEquals("the phone of the old key is let go", phone, app.rust.phones.last())
            assertFalse(
                phone.key.contentEquals(
                    app.rust.phones
                        .last()
                        .key,
                ),
            )
            app.says(revoked)
            start(app.phone).phone.assertForgotten("after the next start", shown = 2)
        }

    /** Its screen closes it only once the user has the app before them again. */
    @Test
    fun `a page that is still open after the word keeps no look again, also once paired anew`() =
        runTest {
            val app = paired()
            val loads = checkNotNull(app.pages.alive.value.shown).loads()
            val says = { text: String ->
                loads.hears(text, "its way") {}
                runCurrent()
            }
            loads.root()
            says(ScriptedView.HELLO)
            says(look("light"))
            assertEquals("light", app.look())
            assertTrue("light" in app.phone.look().readText())

            app.says(revoked)
            says(look("after the word"))
            assertFalse(File(app.root, "pages/${id()}").exists())
            app.pairs()
            app.comes()
            assertTrue(File(app.root, "pages/${id()}").isDirectory)
            says(look("after the yes"))
            assertFalse(app.phone.look().exists())
            assertNull(app.look())
            app.draws()
            says(look("later still"))
            assertTrue("dark" in app.phone.look().readText())
            assertEquals("dark", start(app.phone).look())
        }

    @Test
    fun `an app that is killed after any step of it finishes at the next start`() =
        runTest {
            val phone = paired().phone
            val moments =
                moments(phone, "moment") { app ->
                    app.comes()
                    app.draws()
                    app.says(revoked)
                }
            val written = moments.filter { it.entry().isForgotten }
            val before = moments - written.toSet()
            assertTrue(
                "${before.size} and ${written.size}",
                before.isNotEmpty() && written.size > 2,
            )
            assertTrue("first the key", File(written.first().root, "pages/${id()}").isDirectory)

            assertTrue("with the look", written.first().look().isFile)

            val half = written.first().halfDeleted("moment")
            assertTrue("${half.size}", half.size > ui.files.size)
            for ((count, moment) in (written + half).withIndex()) {
                val next = start(moment)
                assertEquals(Stands.NotPaired, next.onHost.host.stands)
                next.phone.assertForgotten("moment $count")
                next.pairs()
                next.comes()
                assertNull("moment $count: the look", next.look())
            }
            // Where nothing was written yet, the host says it again.
            for ((count, moment) in before.withIndex()) {
                val next = start(moment)
                next.says(revoked)
                start(next.phone).phone.assertForgotten("before $count")
            }
        }

    @Test
    fun `and so does one that is killed after any step of that start`() =
        runTest {
            val first = paired()
            val killed =
                moments(first.phone, "moment") { it.says(revoked) }.first { it.entry().isForgotten }
            val moments = moments(killed, "next") {}
            assertTrue("${moments.size}", moments.size > 2)
            for ((count, moment) in moments.withIndex()) {
                start(moment).phone.assertForgotten("moment $count")
            }
            moments.last().assertForgotten("at the end")
        }

    private fun Phone.entry(): Entry = Entry.read(File(root, "hosts/${id()}.json").readText())

    /** Does [does] with an app that has all of a host, and holds that all of it is still there. */
    private fun nothingGoes(
        what: String,
        does: suspend TestScope.(Running) -> Unit,
    ) = runTest {
        val root = "phone ${temporary.root.list()?.size}"
        val app = paired(root)
        val before = app.phone.copy("$root before").all()
        does(app)
        runCurrent()
        assertEquals(what, before, app.phone.all())
        assertEquals(what, Stands.Paired, app.onHost.host.stands)
        val next = start(app.phone)
        assertEquals("$what, at the next start", before, next.phone.all())
        assertEquals(what, Standing.Reaching(null), next.onHost.link.value)
        next.comes()
        assertEquals(what, "a draft", next.web.profiles[next.view.profile])
    }

    @Test
    fun `however else the link stands, nothing is deleted`() {
        val others = everyStanding - revoked
        assertEquals(everyStanding.size - 1, others.size)
        for (standing in others) nothingGoes("$standing") { it.says(standing) }
    }

    @Test
    fun `whatever comes of what the page and the app ask, nothing is deleted`() {
        for (failed in everyAskFailed) {
            nothingGoes("$failed") { app ->
                app.link.answers = { failed }
                app.link.comesOf = { CameOf.NotPaired }
                app.link.tells = flowOf(failed)
                app.view.asksAll()
                // Another UI, whose files the app asks for by itself.
                app.says(MadeUpUi("two").up)
            }
        }
        for (came in everyCameOf) {
            nothingGoes("$came") { app ->
                app.link.comesOf = { came }
                app.link.tells = flowOf(AskFailed.NotPaired)
                app.view.asksAll()
            }
        }
    }

    /** One of each kind that a page may ask for. */
    private fun ScriptedView.asksAll() {
        val named =
            """{"content-type":"application/json","swarmed-press":"${PRESS.key}",""" +
                """"swarmed-run":"${PRESS.run}"}"""
        val asks =
            listOf(
                """"id":1,"method":"POST","path":"/api/call/session_events","pieces":0""",
                """"id":2,"method":"POST","path":"/api/call/session_send","pieces":1""",
                """"id":3,"method":"GET","path":"/api/events","pieces":0""",
                """"id":4,"method":"POST","path":"/api/press","pieces":0""",
            )
        for (ask in asks) says("""{"type":"ask",$ask,"headers":$named}""")
        says(ScriptedPage.piece(2, "{}", last = true))
    }

    @Test
    fun `no try to pair that fails deletes anything`() {
        for (failed in everyPairFailed) {
            nothingGoes("$failed") { app ->
                val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
                attempt.phone.pair(studio, "a phone")
                attempt.failed(failed)
            }
        }
    }

    /** What a write meets is the same as with a full disk. */
    @Test
    fun `a disk that does not take it leaves everything as it was, and it is tried again`() =
        runTest {
            val app = paired()
            val before = app.phone.all()
            val inTheWay = File(app.root, "hosts/${id()}.json.new/x").apply { mkdirs() }
            app.says(revoked)
            assertEquals(before, app.phone.all())
            assertEquals("it is not forgotten yet", Stands.Paired, app.onHost.host.stands)
            assertEquals(revoked, app.onHost.link.value)
            advanceTimeBy(5.minutes)
            assertEquals(before, app.phone.all())

            inTheWay.parentFile?.deleteRecursively()
            advanceTimeBy(1.minutes + 1.seconds)
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertTrue(app.phone.entry().isForgotten)
            start(app.phone).phone.assertForgotten("in the end")
        }

    @Test
    fun `a host that is paired anew before the disk took it is not forgotten`() =
        runTest {
            val app = paired()
            val inTheWay = File(app.root, "hosts/${id()}.json.new/x").apply { mkdirs() }
            app.says(revoked)
            inTheWay.parentFile?.deleteRecursively()
            app.pairs()
            advanceTimeBy(5.minutes)
            assertEquals(Stands.Paired, app.onHost.host.stands)
            assertNotNull(app.phone.entry().key)
        }

    @Test
    fun `a try that is under way keeps its key, and its yes finds nothing of before`() =
        runTest {
            val app = paired()
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            val old = app.view
            app.says(revoked)
            val left = app.phone.entry()
            assertNull(left.key)
            assertNotNull(left.askedKey)
            assertEquals("a key is still there", Stands.AskedAnew, app.onHost.host.stands)

            assertTrue(attempt.paired() is Saved.Yes)
            runCurrent()
            assertSame("it has the phone of before", app.rust.phones.single(), attempt.phone)
            assertEquals(Stands.Paired, app.onHost.host.stands)
            assertTrue(old.isClosed)
            assertEquals("", app.web.profiles[old.profile])
            app.comes()
            assertNotEquals(old.profile, app.view.profile)
            app.draws()

            val next = start(app.phone)
            assertEquals("the old one is gone", setOf(app.view.profile), next.web.profiles.keys)
            assertEquals(emptySet<String>(), next.phone.entry().left)
            next.comes()
            assertEquals("a draft", next.web.profiles[next.view.profile])
        }

    @Test
    fun `a try whose yes may still come leaves its key, and one that is refused leaves none`() {
        for ((failed, stays) in listOf(PairFailed.TryAgain to true, PairFailed.Refused to false)) {
            runTest {
                val app = paired("phone $stays")
                val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
                app.says(revoked)
                attempt.failed(failed)
                runCurrent()
                assertEquals(stays, app.phone.entry().askedKey != null)
                val stands = if (stays) Stands.AskedAnew else Stands.NotPaired
                assertEquals("$failed", stands, app.onHost.host.stands)
                val next = start(app.phone)
                assertEquals("$failed, at the next start", stands, next.onHost.host.stands)
                if (!stays) next.phone.assertForgotten("$failed")
                val again = (next.hosts.ready(studio) as Ready.Go).attempt
                val key =
                    app.rust.phones
                        .first()
                        .key
                val now =
                    next.rust.phones
                        .last()
                        .key
                assertEquals(stays, now.contentEquals(key))
                again.failed(PairFailed.Refused)
                runCurrent()
                assertEquals("no key is left", Stands.NotPaired, next.onHost.host.stands)
                start(next.phone).phone.assertForgotten("$failed, then refused")
            }
        }
    }

    @Test
    fun `a key that a try left is gone after a week, and is said to be`() =
        runTest {
            val app = paired()
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            app.says(revoked)
            attempt.failed(PairFailed.TryAgain)
            now += 6.days.inWholeMilliseconds
            assertEquals(Stands.AskedAnew, start(app.phone).onHost.host.stands)
            now += 2.days.inWholeMilliseconds
            val next = start(app.phone)
            assertEquals(Stands.NotPaired, next.onHost.host.stands)
            next.phone.assertForgotten("after a week")
        }

    /** That a host is not among those that were read says nothing of its pairing. */
    @Test
    fun `a start that cannot read a host, or list any, deletes nothing of what there is of it`() =
        runTest {
            val unread: Map<String, (File) -> Unit> =
                mapOf(
                    "of a newer app" to
                        { it.writeText(JSONObject(it.readText()).put("format", 2).toString()) },
                    "broken" to { it.writeText("{") },
                    "not to be read" to { it.inTheWay(File::mkdir) },
                    "not to be listed" to
                        { it.parentFile?.inTheWay { folder -> folder.writeText("in the way") } },
                )
            for ((what, breaks) in unread) {
                val phone = paired(what).phone
                val hosts = File(phone.root, "hosts")
                val good = File(temporary.root, "$what, as it was")
                hosts.copyRecursively(good)
                breaks(File(hosts, "${id()}.json"))
                val before = phone.all()
                val start = start(phone)
                assertSame(what, Shown.Nobody, start.hosts.shown.value)
                assertEquals(what, before, phone.all())

                hosts.deleteRecursively()
                good.copyRecursively(hosts)
                val next = start(phone)
                assertEquals(what, "dark", next.look())
                next.comes()
                assertEquals(what, "a draft", next.web.profiles[next.view.profile])
            }
        }

    /** Something else is where this was. */
    private fun File.inTheWay(puts: (File) -> Unit) {
        deleteRecursively()
        puts(this)
    }

    @Test
    fun `what there is of a host without a file goes at the next start`() =
        runTest {
            for (gone in listOf("hosts/${id()}.json", "hosts")) {
                val phone = paired("without $gone".replace('/', ' ')).phone
                File(phone.root, gone).deleteRecursively()
                start(phone)
                assertEquals(
                    gone,
                    emptyList<File>(),
                    File(phone.root, "pages").listFiles()?.toList(),
                )
            }
        }

    /** The word may be over before the screens hear it, as the yes comes right after it. */
    @Test
    fun `a yes that follows at once does not bring back the page of before`() =
        runTest {
            val app = paired()
            val old = app.view
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            app.link.says(revoked)
            attempt.paired()
            runCurrent()
            app.comes()
            assertTrue(old.isClosed)
            assertNotEquals(old.profile, app.view.profile)
            assertEquals("", app.web.profiles[old.profile])
        }

    /** From an app that kept all of such a host, and that knew nothing of profiles. */
    @Test
    fun `a host that an older app left whole goes at the first start`() =
        runTest {
            val phone = paired().phone
            val file = File(phone.root, "hosts/${id()}.json")
            val old = JSONObject(file.readText()).apply { remove("profile") }
            file.writeText(old.put("stands", "unpaired").toString())
            val next = start(Phone(phone.root, mutableMapOf(id() to "a draft")))
            assertEquals(Stands.NotPaired, next.onHost.host.stands)
            assertEquals(emptyList<Any>(), next.rust.phones)
            next.phone.assertForgotten("at once")
        }

    @Test
    fun `a relay that comes after the word is not written`() =
        runTest {
            val app = paired()
            val link = app.link
            link.names("https://moved.example")
            link.says(revoked)
            runCurrent()
            assertEquals(emptyList<String>(), app.phone.entry().relays)
        }
}
