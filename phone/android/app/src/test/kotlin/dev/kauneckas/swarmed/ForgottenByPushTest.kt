package dev.kauneckas.swarmed

import android.app.Application
import dev.kauneckas.swarmed.hosts.Entry
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.notices.PushAddress
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * That the last push of a host, by which it says "not paired", has the phone forget it: all of it is gone
 * from the disk by the time that whoever brought the push is let go. And that nothing else goes by it.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class ForgottenByPushTest : StartsApp() {
    /** The user turned on the notices of this host, which sends them to the instance of this [name]. */
    private suspend fun Running.hasNotices(
        name: String,
        code: MadeUpCode = studio,
    ) {
        val address = PushAddress("the way here", "for them", "for this phone")
        val place = Place(Instance(name, "a key"), address).taken(emptySet())
        val disk = hosts.notices.all().getValue(code.id())
        assertTrue(disk.change { it.turned(isOn = true).with(place = place) })
    }

    /** Two hosts, with all that there ever is of one on the phone. The Mac is shown. */
    private suspend fun TestScope.two(root: String = "phone"): Phone {
        wanted.value = Wanted(isUp = true)
        val app = paired(root)
        app.hasNotices("one")
        app.pairs(mac, "Mac")
        app.comes()
        app.draws()
        app.hasNotices("two", mac)
        runCurrent()
        return app.phone
    }

    /** Android starts the app for a push, and nobody has it before them. */
    private fun TestScope.startsForPush(phone: Phone): Running {
        wanted.value = Wanted(isUp = false)
        return start(phone, isOpen = false)
    }

    /** As the app does it. Nothing is waited for after that: Android may end the app then. */
    private suspend fun Running.lastPush(
        instance: String = "one",
        code: MadeUpCode = studio,
    ) {
        hosts.notPaired(code.id(), instance)
        pages.forgottenGo()
    }

    private fun Phone.entry(code: MadeUpCode = studio): Entry =
        Entry.read(File(root, "hosts/${id(code)}.json").readText())

    /** All that is on the phone of one host. */
    private fun Phone.of(
        code: MadeUpCode,
        profile: String,
    ): Map<String, String> = all().filterKeys { id(code) in it || profile in it }

    /** That the disk has nothing of the host but how the user knows it, and what Google has to hear. */
    private fun Phone.assertForgotten(
        why: String,
        code: MadeUpCode = studio,
        instance: String = "one",
    ) {
        val entry = entry(code)
        assertTrue("$why: the key and the relays", entry.isForgotten)
        assertNull("$why: the key of a try", entry.askedKey)
        val notices = JSONObject(checkNotNull(entry.notices))
        assertEquals("$why: the notices", listOf("left"), notices.keys().asSequence().toList())
        val left = notices.getJSONArray("left")
        assertEquals("$why: for Google", 1, left.length())
        assertEquals("$why: for Google", instance, left.getJSONObject(0).getString("name"))
        assertFalse("$why: the folder", File(root, "pages/${id(code)}").exists())
    }

    @Test
    fun `an app that nobody opened forgets the host at once, and WebView has its turn later`() =
        runTest {
            for ((code, instance) in listOf(studio to "one", mac to "two")) {
                val phone = two("phone of $instance")
                val other = if (code == mac) studio else mac
                val (own, others) =
                    listOf(
                        code,
                        other,
                    ).map { checkNotNull(phone.entry(it).profile) }
                val before = phone.of(other, others)
                assertTrue("$before", before.size > ui.files.size)

                val app = startsForPush(phone)
                app.lastPush(instance, code)
                phone.assertForgotten(instance, code, instance)
                assertEquals("the other keeps all", before, phone.of(other, others))
                assertFalse("nothing loads WebView", app.web.isLoaded)
                assertEquals("so this waits", "a draft", phone.profiles[own])
                assertEquals("no link", emptyList<String>(), app.rust.links.flatMap { it.looks })
                assertFalse("no call", app.rust.phones.any { it.isOpen })

                app.watched.inUse.value = true
                runCurrent()
                assertNull("until somebody opens it", phone.profiles[own])
                assertEquals(before, phone.of(other, others))
            }
        }

    /** The one of them is shown, and the page of the other waits behind it. */
    @Test
    fun `with pages alive the one of the host ends first, before the user or behind the lock`() =
        runTest {
            for (isLocked in listOf(false, true)) {
                for ((code, instance) in listOf(studio to "one", mac to "two")) {
                    val why = "$instance, locked: $isLocked"
                    val app = start(two("phone of $why"))
                    app.comes()
                    app.hosts.show(studio.id())
                    app.comes()
                    val profile = checkNotNull(app.phone.entry(code).profile)
                    val view = app.web.opened.single { it.profile == profile }
                    assertEquals(why, 2, app.web.opened.count { !it.isClosed })
                    app.watched.inUse.value = !isLocked
                    runCurrent()

                    app.lastPush(instance, code)
                    app.phone.assertForgotten(why, code, instance)
                    runCurrent()
                    assertTrue(why, view.isClosed)
                    assertFalse(why, view.hasRenderer)
                    assertEquals(why, "", app.phone.profiles[profile])
                    assertEquals("$why: the other", 1, app.web.opened.count { !it.isClosed })
                    val stands =
                        app.hosts.all.value
                            .associate { it.id to it.stands }
                    assertEquals(why, 1, stands.values.count { it == Stands.Paired })
                    assertEquals(why, Stands.NotPaired, stands[code.id()])
                }
            }
        }

    @Test
    fun `the user who has the host before them sees that it is not paired any more`() =
        runTest {
            val app = start(two())
            app.comes()
            app.lastPush("two", mac)
            runCurrent()
            assertEquals(mac.id(), app.onHost.host.id)
            assertEquals(revoked, app.onHost.link.value)
            assertEquals("and the link is over", 0, app.rust.links.size)
        }

    @Test
    fun `an app that is killed after any step of it finishes at the next start`() =
        runTest {
            val phone = two()
            wanted.value = Wanted(isUp = false)
            val moments = moments(phone, "moment", isOpen = false) { it.lastPush() }
            val (gone, before) = moments.partition { it.entry().isForgotten }
            assertTrue("${before.size} and ${gone.size}", before.isNotEmpty() && gone.size > 1)
            val folder = File(gone.first().root, "pages/${id()}")
            assertTrue("the key goes before all else", folder.isDirectory)
            val half = gone.first().halfDeleted("moment")
            assertTrue("${half.size}", half.size > ui.files.size)
            for ((count, moment) in (gone + half).withIndex()) {
                startsForPush(moment)
                moment.assertForgotten("moment $count")
            }
            for (moment in before) assertNotNull(moment.entry().key)
        }

    @Test
    fun `the same push once more changes nothing`() =
        runTest {
            val app = startsForPush(two())
            app.lastPush()
            val once = app.phone.all()
            app.lastPush()
            assertEquals(once, app.phone.all())
        }

    /** What it is for is over in each case, but the phone is paired with that host. */
    @Test
    fun `one that comes for another instance than the host has now changes nothing`() =
        runTest {
            val cases: Map<String, suspend (Running) -> Unit> =
                mapOf(
                    "paired anew by the same key" to
                        { app ->
                            val key = checkNotNull(app.phone.entry().key)
                            app.pairs()
                            assertArrayEquals("the same", key, app.phone.entry().key)
                        },
                    "paired anew by another key" to
                        { app ->
                            app.says(revoked)
                            app.pairs()
                        },
                    "turned off meanwhile" to
                        { app ->
                            val disk =
                                app.hosts.notices
                                    .all()
                                    .getValue(studio.id())
                            assertTrue(disk.change { it.turned(isOn = false) })
                        },
                )
            for ((what, happens) in cases) {
                val app = start(two(what))
                app.hosts.show(studio.id())
                happens(app)
                app.comes()
                app.draws()
                app.assertNothingGoes(what, "one", studio)
                assertEquals(what, Stands.Paired, app.onHost.host.stands)
            }
            val app = start(two())
            app.assertNothingGoes("that of the other host", "two", studio)
            app.assertNothingGoes("that of the other host", "one", mac)
        }

    private suspend fun Running.assertNothingGoes(
        why: String,
        instance: String,
        code: MadeUpCode,
    ) {
        val before = phone.all()
        lastPush(instance, code)
        assertEquals(why, before, phone.all())
        assertNotNull(why, phone.entry(code).key)
    }

    @Test
    fun `the last push of the new pairing counts again`() =
        runTest {
            val app = start(two())
            app.pairs()
            app.hasNotices("three")
            app.lastPush("one")
            assertEquals(Stands.Paired, app.onHost.host.stands)
            app.lastPush("three")
            runCurrent()
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertFalse(File(app.root, "pages/${id()}").exists())
        }

    /** What a write meets is the same as with a full disk. */
    @Test
    fun `a disk that does not take it leaves all as it was, and all goes once it does`() =
        runTest {
            val app = startsForPush(two())
            val before = app.phone.all()
            val inTheWay = File(app.root, "hosts/${id()}.json.new/x").apply { mkdirs() }
            app.lastPush()
            assertEquals(before, app.phone.all())
            advanceTimeBy(5.minutes)
            assertEquals(before, app.phone.all())

            inTheWay.parentFile?.deleteRecursively()
            advanceTimeBy(1.minutes + 1.seconds)
            app.phone.assertForgotten("in the end")
            assertFalse(app.web.isLoaded)
        }

    @Test
    fun `a try that is under way keeps its key, and its yes counts`() =
        runTest {
            val app = start(two())
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            app.lastPush()
            val left = app.phone.entry()
            assertNull(left.key)
            assertNotNull(left.askedKey)
            assertFalse(File(app.root, "pages/${id()}").exists())

            assertTrue(attempt.paired() is Saved.Yes)
            runCurrent()
            app.assertNothingGoes("late", "one", studio)
            assertEquals(Stands.Paired, app.onHost.host.stands)
        }

    /** That a host was not read says nothing of its pairing. Its next link tells the app. */
    @Test
    fun `a host whose file cannot be read just now keeps everything`() =
        runTest {
            val phone = two()
            val file = File(phone.root, "hosts/${id()}.json")
            val good = file.readText()
            file.writeText("{")
            val app = startsForPush(phone)
            assertEquals(mac.id(), (app.hosts.shown.value as Shown.OnHost).host.id)
            val before = phone.all()
            app.lastPush()
            app.lastPush("two", mac)
            phone.assertForgotten("the other", mac, "two")
            assertTrue(File(phone.root, "pages/${id()}").isDirectory)
            assertEquals(before.filterKeys { id() in it }, phone.all().filterKeys { id() in it })
            file.writeText(good)
            assertEquals(
                "dark",
                start(phone).run {
                    hosts.show(studio.id())
                    runCurrent()
                    look()
                },
            )
        }
}
