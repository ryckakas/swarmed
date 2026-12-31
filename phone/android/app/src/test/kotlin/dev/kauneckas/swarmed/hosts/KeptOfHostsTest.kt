package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.notices.HostHas
import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.LastTold
import dev.kauneckas.swarmed.notices.NoticesDisk
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What is kept of each host for its notices: from start to start, and as the host goes. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = android.app.Application::class)
class KeptOfHostsTest : StartsApp() {
    private val address = PushAddress("the way here", "for them", "for this phone")
    private val told = LastTold(number = 7, start = 1, waits = emptySet())

    private fun Running.disk(code: MadeUpCode = studio): NoticesDisk =
        checkNotNull(
            hosts.notices.hosts.value[code.id()],
        )

    private fun Running.kept(code: MadeUpCode = studio): KeptNotices = disk(code).now.value

    /** As it is once the host sends its notices to the instance of this [name]. */
    private suspend fun Running.setUp(
        name: String = "one",
        code: MadeUpCode = studio,
    ): Running {
        val place = Place(Instance(name, "a key"), address).taken(emptySet())
        assertTrue(disk(code).change { it.turned(isOn = true).with(place = place, told = told) })
        return this
    }

    private fun Phone.file(code: MadeUpCode = studio) = File(root, "hosts/${id(code)}.json")

    /** What the file of the Studio has for its notices. */
    private fun Phone.notices(): JSONObject? =
        file().takeIf { it.isFile }?.let { JSONObject(it.readText()).optJSONObject("notices") }

    private fun JSONObject?.fields(): Set<String> =
        this
            ?.keys()
            ?.asSequence()
            .orEmpty()
            .toSet()

    @Test
    fun `it is there at the next start, and the address only encrypted`() =
        runTest {
            val app = paired().setUp()
            for (secret in listOf(address.address, address.key, address.secret)) {
                assertFalse(
                    app.phone
                        .all()
                        .values
                        .any { secret in it },
                )
            }
            val kept = start(app.phone).kept()
            assertTrue(kept.isFor("one"))
            assertEquals(true, kept.place?.address?.isSameAs(address))
            assertEquals(HostHas.Yes, kept.place?.hostHas)
            assertEquals(told, kept.told)
        }

    @Test
    fun `an address is read for its own host and its own instance alone`() =
        runTest {
            val app = paired().setUp()
            app.pairs(mac, "Mac")
            app.setUp("two", mac)
            val notices = app.phone.notices()
            val file = app.phone.file(mac)
            file.writeText("${JSONObject(file.readText()).put("notices", notices)}")
            assertNull("of another host", start(app.phone).kept(mac).place?.address)

            checkNotNull(notices).getJSONObject("instance").put("name", "three")
            val own = app.phone.file()
            own.writeText("${JSONObject(own.readText()).put("notices", notices)}")
            val kept = start(app.phone).kept()
            assertNull("of another instance", kept.place?.address)
            assertEquals("it is asked for anew", true, kept.place?.isSpent)
        }

    @Test
    fun `it is not encrypted again as something else changes, and not written if nothing does`() =
        runTest {
            val app = paired().setUp()
            val count = forNotices.lengths.size
            val disk = app.disk()
            assertTrue(disk.change { it.told("one", told.copy(number = 8)) })
            assertEquals(count, forNotices.lengths.size)

            val file = app.phone.file()
            file.writeText("nobody wrote this again")
            assertTrue(disk.change { it })
            assertEquals("nobody wrote this again", file.readText())
        }

    @Test
    fun `another address of the same instance is there at the next start, still to be told`() =
        runTest {
            val app = paired().setUp()
            val another = PushAddress("another way here", address.key, address.secret)
            assertTrue(app.disk().change { kept -> kept.at("one") { hearsOf(another) } })
            val place = start(app.phone).kept().place
            assertEquals(true, place?.address?.isSameAs(another))
            assertEquals(HostHas.No, place?.hostHas)
            assertNull(place?.toldOff)
            assertEquals(false, place?.isSpent)
            assertFalse(
                app.phone
                    .all()
                    .values
                    .any { another.address in it },
            )
        }

    @Test
    fun `what the disk does not take, or cannot be encrypted, is not kept`() =
        runTest {
            val app = paired().setUp()
            val before = app.kept()
            val full = File(app.root, "hosts/${id()}.json.new/x").apply { mkdirs() }
            assertFalse(app.disk().change { it.turned(isOn = false) })
            assertSame(before, app.kept())
            checkNotNull(full.parentFile).deleteRecursively()

            forNotices.seals = false
            val other = PushAddress("another", "for them", "for this phone")
            val place = Place(Instance("two", "a key"), other)
            assertFalse(app.disk().change { it.with(place = place) })
            assertSame(before, app.kept())
            assertTrue("the rest is", app.disk().change { it.turned(isOn = false) })
            assertFalse(app.kept().isOn)
        }

    /** Killed at any point it has all of it, or nothing but what the push service has to hear. */
    @Test
    fun `one that says that the phone is not paired leaves only its instance, in the one write`() =
        runTest {
            val phone = paired().setUp().phone
            val moments =
                moments(phone, "moment") { app ->
                    app.comes()
                    app.says(revoked)
                }
            assertGone(moments, "unpaired")
        }

    @Test
    fun `and so does one that the user removes`() =
        runTest {
            val phone = paired().setUp().phone
            val moments =
                moments(phone, "moment") { app ->
                    app.rust.unpairs = { Unpaired.OffTheList }
                    app.hosts.unpair(studio.id())
                    runCurrent()
                }
            assertGone(moments, "unpaired")
        }

    private suspend fun TestScope.assertGone(
        moments: List<Phone>,
        word: String,
    ) {
        val (gone, before) =
            moments.partition { JSONObject(it.file().readText()).getString("stands") == word }
        assertTrue("${before.size} and ${gone.size}", before.isNotEmpty() && gone.isNotEmpty())
        for (moment in before) assertTrue(start(moment).kept().isFor("one"))
        for (moment in gone) {
            assertEquals(setOf("left"), moment.notices().fields())
            val app = start(moment)
            val kept = app.kept()
            assertTrue(kept.isGone)
            assertEquals(listOf("one"), kept.left.map { it.name })
            assertTrue("nobody turns it on", app.disk().change { it.turned(isOn = true) })
            assertFalse(app.kept().isOn)

            val disk = app.disk()
            assertTrue(disk.change { it.without(kept.left.single()) })
            assertNull("it is in nobody's way", app.hosts.notices.all()[studio.id()])
            assertTrue(disk.now.value.isGone)
            assertNull(app.phone.notices())
        }
    }

    @Test
    fun `the file of a removed host goes once the push service has heard of it`() =
        runTest {
            val app = paired().setUp()
            app.rust.unpairs = { Unpaired.OffTheList }
            app.hosts.unpair(studio.id())
            runCurrent()
            val next = start(app.phone)
            assertTrue("it is told first", next.phone.file().isFile)
            val left = next.kept().left.single()
            assertTrue(next.disk().change { it.without(left) })
            assertFalse(next.phone.file().exists())
        }

    @Test
    fun `one that is paired again as it is keeps its key, and its notices begin anew`() =
        runTest {
            val app = paired().setUp()
            val key = { studio.keptIn(app.phone)?.key }
            val before = checkNotNull(key())
            app.pairs()
            assertArrayEquals(before, key())
            assertTrue(app.kept().isOn)
            app.assertBeginsAnew()
        }

    @Test
    fun `one whose key was lost has nothing of before, but that the user wants them`() =
        runTest {
            val phone = paired().setUp().phone
            safe.replacesKey()
            val app = start(phone)
            assertTrue("it cannot be reached", app.hosts.shown.value is Shown.KeyUnreadable)
            assertTrue(app.kept().isFor("one"))
            app.pairs()
            assertTrue("it was not forgotten", app.kept().isOn)
            app.assertBeginsAnew()
            assertEquals(setOf("on", "left"), app.phone.notices().fields())
        }

    /** Whoever calls their computer the same gets nothing by it. */
    @Test
    fun `it is the same host by its own key alone, and not by its name or its place`() =
        runTest {
            val phone = paired().setUp().phone
            safe.replacesKey()
            val app = start(phone)
            app.pairs(mac, name = "Studio")
            val names =
                app.hosts.all.value
                    .map { it.name }
            assertEquals(listOf("Studio", "Studio"), names)
            assertFalse("another host", app.kept(mac).isOn)
            assertNull(app.kept(mac).place)
            assertTrue("this one waits for its own", app.kept().isFor("one"))

            app.pairs(studio, name = "Another name")
            assertTrue("the same host", app.kept().isOn)
            app.assertBeginsAnew()
            assertFalse(app.kept(mac).isOn)
        }

    @Test
    fun `one that was forgotten has nothing of before, and has them off`() =
        runTest {
            val app = paired().setUp()
            app.says(revoked)
            app.pairs()
            assertFalse(app.kept().isOn || app.kept().isGone)
            app.assertBeginsAnew()
        }

    private fun Running.assertBeginsAnew() {
        assertNull(kept().place)
        assertEquals(LastTold.Nothing, kept().told)
        assertEquals(listOf("one"), kept().left.map { it.name })
    }

    /** A try has a file of its own then, which can be read. That says nothing of the one set aside. */
    @Test
    fun `a host whose file cannot be read is unread until it is paired anew, also in a try`() =
        runTest {
            val phone = paired().setUp().phone
            phone.file().writeText("nobody reads this now")
            val app = start(phone)
            app.pairs(mac, "Mac")
            app.assertUnread(studio)

            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            assertEquals(EntryStands.Asked, studio.keptIn(phone)?.stands)
            app.assertUnread(studio)
            attempt.failed(PairFailed.Used)
            app.assertUnread(studio)

            app.pairs(studio)
            assertTrue(
                app.hosts.notices
                    .unread()
                    .isNone,
            )
        }

    @Test
    fun `where the files cannot be listed all may be unread but those that were read`() =
        runTest {
            val app = paired().setUp()
            val folder = File(app.root, "hosts")
            folder.setReadable(false)
            val unread = app.hosts.notices.unread()
            folder.setReadable(true)
            assertFalse(unread.isNone)
            assertFalse(unread.mayHave(studio.id().hashed()))
            assertTrue(unread.mayHave(mac.id().hashed()))
            assertTrue(
                app.hosts.notices
                    .unread()
                    .isNone,
            )
        }

    private suspend fun Running.assertUnread(code: MadeUpCode) {
        val unread = hosts.notices.unread()
        assertFalse(unread.isNone)
        assertTrue(unread.mayHave(code.id().hashed()))
        assertFalse(unread.mayHave(mac.id().hashed()))
        assertNull("it is none of those", hosts.notices.all()[code.id()])
    }

    private fun MadeUpCode.keptIn(phone: Phone): Entry? =
        HostFiles(File(phone.root, "hosts")).read().find { it.id == id() }

    @Test
    fun `what is asked for before the files were read waits for that`() =
        runTest {
            val phone = paired().setUp().phone
            val app = start(phone)
            assertEquals(
                setOf(studio.id()),
                app.hosts.notices
                    .all()
                    .keys,
            )
        }

    /** A push writes what it told, and a link meanwhile what became of the registration. */
    @Test
    fun `whatever is written at the same moment is all there, of one host and of two`() = atOnce()

    private fun atOnce(threads: CoroutineDispatcher = Dispatchers.IO) {
        val life = CoroutineScope(SupervisorJob() + threads)
        val folder = File(temporary.root, "at-once")
        val starts = {
            val phones = Phones(MadeUpRust(), safe, "1")
            KeptHosts(folder, phones, { now }, life, wanted, forNotices)
        }
        val times = 40
        runBlocking(threads) {
            val hosts = starts()
            for (code in listOf(studio, mac)) {
                assertTrue((hosts.ready(code) as Ready.Go).attempt.paired() is Saved.Yes)
                val place = Place(Instance("one", "a key"), address)
                val disk = hosts.notices.all().getValue(code.id())
                disk.change { it.turned(isOn = true).with(place = place) }
                repeat(times) { time ->
                    launch { disk.change { it.told("one", it.told.next()) } }
                    launch { disk.change { it.with(left = it.left + Instance("$time", "a key")) } }
                }
            }
        }
        runBlocking {
            val kept =
                starts()
                    .notices
                    .all()
                    .values
                    .map { it.now.value }
            assertEquals(2, kept.size)
            for (one in kept) {
                assertEquals("no push is lost", times.toLong(), one.told.number)
                assertEquals("nor what a link did", times, one.left.toSet().size)
                assertTrue(checkNotNull(one.place?.address).isSameAs(address))
            }
        }
        life.cancel()
    }

    private fun LastTold.next() = copy(number = (number ?: 0) + 1)
}
