package dev.kauneckas.swarmed

import android.app.Application
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * That nothing stays on the phone of a host that the user removes, whenever the app may be killed, and
 * that all of the others does.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class RemovingTest : StartsApp() {
    private val Running.names get() = hosts.all.value.map { it.name }

    /** The hosts that the user is told of, and whether each is being asked. */
    private val Running.told get() =
        hosts.removed.now.value
            .map { it.name to it.isAsked }

    /** With the Mac too, whose page has all that the Studio's has. The Mac is shown. */
    private suspend fun TestScope.two(root: String = "phone"): Running {
        val app = paired(root)
        app.pairs(mac, "Mac")
        app.comes()
        app.draws()
        return app
    }

    private suspend fun TestScope.shows(
        app: Running,
        code: MadeUpCode,
    ) {
        app.hosts.show(code.id())
        runCurrent()
        app.comes()
    }

    /** What there is of a host on the phone, but for its own file. */
    private fun Phone.of(code: MadeUpCode): Map<String, String> {
        val file = File(root, "hosts/${id(code)}.json")
        val fields = if (file.isFile) JSONObject(file.readText()) else JSONObject()
        val profile = fields.optString("profile")
        return all().filterKeys { "pages/${id(code)}" in it || it == "profile $profile" }
    }

    private fun Phone.fields(code: MadeUpCode): Set<String> {
        val fields = JSONObject(File(root, "hosts/${id(code)}.json").readText())
        assertEquals("[]", fields.getJSONArray("relays").toString())
        assertEquals(0, fields.getInt("shown"))
        return fields.keys().asSequence().toSet()
    }

    private val stays = setOf("format", "id", "name", "colour", "stands", "shown", "relays")

    @Test
    fun `what another app shared stays as the last host is unpaired`() =
        runTest {
            val app = paired()
            val shared = File(app.root, "share/1/record")
            shared.parentFile?.mkdirs()
            shared.writeText("sealed")
            app.rust.unpairs = { Unpaired.OffTheList }
            assertTrue(app.hosts.unpair(studio.id()))
            runCurrent()
            start(app.phone)
            assertEquals("sealed", shared.readText())
        }

    @Test
    fun `what its page left goes, whether it was shown, waited or had none, and the other stays`() {
        val cases =
            mapOf<String, suspend TestScope.(Running) -> Running>(
                "shown" to { app -> app.also { shows(it, studio) } },
                "waits" to { app -> app },
                "without a page" to { app -> start(app.phone) },
            )
        for ((case, begins) in cases) {
            runTest {
                val app = begins(two(case))
                val profile = JSONObject(File(app.root, "hosts/${id()}.json").readText())
                val name = profile.getString("profile")
                val others = app.phone.of(mac)
                assertTrue(case, app.phone.of(studio).size > ui.files.size && others.size > 2)
                app.rust.unpairs = { Unpaired.OffTheList }
                app.pages.ownScreen.opens()
                assertTrue(app.hosts.unpair(studio.id()))
                runCurrent()
                assertEquals(case, emptyMap<String, String>(), app.phone.of(studio))
                assertEquals(case, "", app.web.profiles[name])
                for (view in app.web.opened) {
                    assertEquals(case, view.profile == name, view.isClosed)
                    assertEquals(case, view.profile != name, view.hasRenderer)
                }
                assertEquals(case, others, app.phone.of(mac))
                assertTrue("the user is where they were", app.pages.ownScreen.isOpen.value)
                assertEquals("Mac", app.onHost.host.name)
                assertEquals(
                    app.onHost.host.id,
                    app.pages.alive.value.shown
                        ?.id,
                )

                val next = start(app.phone)
                assertFalse(case, name in next.web.profiles)
                assertFalse(case, File(app.root, "hosts/${id()}.json").exists())
                assertEquals(case, others, next.phone.of(mac))
                assertEquals(emptyList<Any>(), next.told)
            }
        }
    }

    @Test
    fun `after the last one the app shows nobody, and its own screen stays open`() =
        runTest {
            val app = paired()
            app.pages.ownScreen.opens()
            assertTrue(app.hosts.unpair(studio.id()))
            runCurrent()
            assertNull(app.pages.alive.value.shown)
            assertEquals(emptyList<Any>(), app.pages.alive.value.all)
            assertTrue(app.pages.ownScreen.isOpen.value)
        }

    /**
     * Killed at any point the app has the host whole, or has nothing of it left that it could be called
     * with. In between the user is told of it, also if the host had just said that it is done.
     */
    @Test
    fun `an app that is killed after any step of it finishes at the next start`() =
        runTest {
            val phone = two().phone
            val others = phone.of(mac)
            val moments =
                moments(phone, "moment") { app ->
                    app.rust.unpairs = { Unpaired.OffTheList }
                    app.hosts.unpair(studio.id())
                    runCurrent()
                }
            val seen = mutableListOf<String>()
            for ((count, moment) in moments.withIndex()) {
                val what = "moment $count"
                val file = File(moment.root, "hosts/${id()}.json")
                val word = JSONObject(file.readText()).optString("removed")
                if (seen.lastOrNull() != word) seen += word
                val next = start(moment)
                assertEquals(what, "Mac", next.onHost.host.name)
                assertEquals(what, others, moment.of(mac))
                if (word.isEmpty()) {
                    assertEquals(what, listOf("Mac", "Studio"), next.names)
                    assertEquals(what, emptyList<Any>(), next.told)
                } else {
                    assertEquals(what, listOf("Mac"), next.names)
                    val told = listOf("Studio" to false).takeIf { word == "may_be_listed" }
                    assertEquals(what, told.orEmpty(), next.told)
                    assertEquals(what, emptyMap<String, String>(), moment.of(studio))
                    val profiles = moment.profiles.keys
                    assertEquals(what, setOf(next.onHost.host.profile), profiles)
                    if (told == null) {
                        assertFalse(what, file.exists())
                    } else {
                        assertEquals(what, stays + "removed", moment.fields(studio))
                    }
                }
                assertEquals("$what: only the shown one is called", 1, next.rust.calls.size)
            }
            assertEquals(listOf("", "may_be_listed", "settled"), seen)
        }

    @Test
    fun `and so does one that is killed after any step of that start`() =
        runTest {
            val phone = two().phone
            val killed =
                moments(phone, "moment") { it.hosts.unpair(studio.id()) }.first { moment ->
                    "may_be_listed" in File(moment.root, "hosts/${id()}.json").readText()
                }
            assertTrue("its page is there still", killed.of(studio).isNotEmpty())
            val moments = moments(killed, "next") {}
            assertTrue("${moments.size}", moments.size > 2)
            for ((count, moment) in moments.withIndex()) {
                val next = start(moment)
                assertEquals("moment $count", listOf("Studio" to false), next.told)
                assertEquals("moment $count", emptyMap<String, String>(), moment.of(studio))
                assertEquals("moment $count", stays + "removed", moment.fields(studio))
            }
        }

    /** As the app of before this one wrote them, with every field that it had. */
    @Test
    fun `the files of an older app are read, and the host is shown that it showed last`() =
        runTest {
            val folder = File(temporary.root, "old/hosts").apply { mkdirs() }
            for ((code, name, shown) in listOf(
                Triple(studio, "Studio", 7),
                Triple(mac, "Mac", 4),
            )) {
                val base = java.util.Base64.getEncoder()
                val key =
                    checkNotNull(safe.seal(ByteArray(32) { shown.toByte() }, code.id().bytes()))
                File(folder, "${id(code)}.json").writeText(
                    """
                    {"format":1,"id":"${base.encodeToString(code.host.id)}",
                    "relays":["${code.host.relays.single()}"],"name":"$name","stands":"paired",
                    "shown":$shown,"colour":"blue","profile":"profile-of-$name",
                    "key":"${base.encodeToString(key)}","answered_at":86400000000}
                    """.trimIndent(),
                )
            }
            val app = start(Phone(folder.parentFile!!, mutableMapOf()))
            assertEquals("Studio", app.onHost.host.name)
            assertEquals("profile-of-Studio", app.onHost.host.profile)
            assertEquals(listOf("Mac", "Studio"), app.names)
            assertEquals(emptyList<Any>(), app.told)
            app.hosts.show(mac.id())
            assertEquals("Mac", start(app.phone).onHost.host.name)
        }
}
