package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.File
import java.nio.file.Files

/** That no host's page gets the folder of another's, whenever the app's process ended before. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class ProfilesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private lateinit var data: File
    private lateinit var cache: File
    private val list get() = File(data, "pref_store")

    @Before
    fun setUp() {
        data = temporary.newFolder("app_webview")
        cache = temporary.newFolder("WebView")
        // What WebView has beside them, and what is no profile's.
        for (other in listOf(
            "Default",
            "Profile",
            "Profile x",
            "Profile 1x",
            "profile 7",
            "Profile 8 ",
        )) {
            for (place in listOf(data, cache)) File(place, "$other/kept").put("its own")
        }
    }

    /** One process of the app, from its start to its end, whatever WebView has written by then. */
    private inner class Process {
        val webView = ScriptedProfiles(data, cache)
        val profiles = Profiles(webView, ProfileFolders(data, cache))

        /** As [AndroidWeb.open] and [PageView] do it, and gives what the page finds. */
        fun opens(name: String): String? {
            profiles.areReady()
            return webView.opens(name)
        }

        /** The same for a page that then keeps [word]. */
        fun keeps(
            name: String,
            word: String,
        ) {
            opens(name)
            webView.keeps(name, word)
        }
    }

    private fun File.put(text: String) {
        parentFile?.mkdirs()
        writeText(text)
    }

    /** Every file below the two places that has [word] in it. */
    private fun with(word: String): List<String> =
        listOf(data, cache).flatMap { place ->
            place.walk().filter { it.isFile && word in it.readText() }.map { it.path }
        }

    private fun all(): Set<String> =
        listOf(data, cache).flatMap { it.walk().map(File::getPath) }.toSet()

    private fun said(): List<String> =
        ShadowLog.getLogsForTag("Swarmed").onEach { assertNull(it.throwable) }.map { it.msg }

    /** The app's process ended before WebView had written that there is this profile. */
    private fun lost(
        name: String,
        word: String,
    ) = Process().keeps(name, word)

    /** The same, once it had. */
    private fun listed(
        name: String,
        word: String,
    ) = Process().apply { keeps(name, word) }.webView.writes()

    @Test
    fun `another host's page finds nothing of one whose profile was never listed`() {
        lost(STUDIO, "roses")
        val next = Process()
        assertNull(next.opens(MAC))
        assertEquals(true, next.profiles.isSure)
        assertEquals(emptyList<String>(), with("roses"))
        assertEquals(emptyList<String>(), said())
    }

    @Test
    fun `the same host's page begins anew, and the other's after it finds nothing either`() {
        lost(STUDIO, "roses")
        val next = Process()
        assertNull(next.opens(STUDIO))
        assertNull(next.opens(MAC))
    }

    @Test
    fun `a page finds what its own host's last one kept, whichever is opened first`() {
        listed(STUDIO, "roses")
        listed(MAC, "tulips")
        lost("a third", "lilies")
        val next = Process()
        assertEquals("tulips", next.opens(MAC))
        assertEquals("roses", next.opens(STUDIO))
        assertNull(next.opens("a fourth"))
        assertEquals(true, next.profiles.isSure)
        assertEquals(emptyList<String>(), with("lilies"))
    }

    @Test
    fun `a host that is unpaired before the next start leaves nothing, and only then is it gone`() {
        lost(STUDIO, "roses")
        val next = Process()
        assertEquals(setOf(STUDIO), next.profiles.delete(setOf(STUDIO)))
        assertEquals(emptyList<String>(), with("roses"))
        assertNull(next.opens(MAC))
    }

    @Test
    fun `one that is paired anew finds nothing of before`() {
        lost(STUDIO, "roses")
        val next = Process()
        assertEquals(setOf(STUDIO), next.profiles.delete(setOf(STUDIO)))
        assertNull(next.opens("Studio, paired anew"))
    }

    @Test
    fun `a process that ends right after it deleted one leaves no other host its number`() {
        listed(STUDIO, "roses")
        assertEquals(setOf(STUDIO), Process().profiles.delete(setOf(STUDIO)))
        assertTrue(STUDIO in list.readText())
        val next = Process()
        assertNull(next.opens(MAC))
        assertEquals(true, next.profiles.isSure)
        assertEquals(emptyList<String>(), with("roses"))
        assertEquals("Profile 2", next.webView.folderOf(MAC))
    }

    @Test
    fun `what an earlier version of the app left goes with whatever is done first`() {
        val first =
            listOf<(Profiles) -> Unit>(
                Profiles::areReady,
                { it.empty("nobody") },
                { it.delete(setOf("nobody")) },
            )
        listed(STUDIO, "roses")
        for (does in first) {
            File(data, "Profile 5/Local Storage/kept").put("lilies")
            File(cache, "Profile 6/HTTP Cache/kept").put("lilies")
            val before = all()
            val next = Process()
            does(next.profiles)
            assertEquals(emptyList<String>(), with("lilies"))
            assertEquals(
                "and nothing else",
                emptyList<String>(),
                (before - all()).filterNot { "Profile 5" in it || "Profile 6" in it },
            )
            assertEquals("roses", next.opens(STUDIO))
        }
    }

    @Test
    fun `it looks once in a process, since what is made after that is not listed yet`() {
        val process = Process()
        process.keeps(STUDIO, "roses")
        process.keeps(MAC, "tulips")
        assertEquals("roses", process.opens(STUDIO))
        assertEquals(
            "not one that was used",
            emptySet<String>(),
            process.profiles.delete(setOf(STUDIO)),
        )
        assertEquals("roses", process.opens(STUDIO))
        assertEquals("tulips", process.opens(MAC))
        assertEquals(true, process.profiles.isSure)
    }

    /**
     * Has the next process find WebView's list as [spoils] leaves it, and holds it to that: nothing goes
     * and nothing is said to be gone but what WebView itself deletes, and one line says so.
     */
    private fun assertNotSure(
        what: String,
        spoils: (ScriptedProfiles) -> Unit,
    ) {
        listed(STUDIO, "roses")
        listed(MAC, "tulips")
        val its = File(data, "Profile 9/Local Storage/kept").apply { put("lilies") }
        val next = Process()
        spoils(next.webView)
        val before = all()
        ShadowLog.clear()
        assertEquals(
            what,
            emptySet<String>(),
            next.profiles.delete(setOf("one that it does not know")),
        )
        assertEquals(what, false, next.profiles.isSure)
        assertEquals(what, before, all())
        val said = said()
        assertEquals("$what: $said", 1, said.size)
        for (word in listOf(STUDIO, MAC, "Profile", "app_webview", temporary.root.path)) {
            assertFalse("$what: $said", said.any { word in it })
        }

        // As without all this: the page is there, and what WebView deletes is gone.
        next.webView.answers = { it }
        assertEquals(what, "roses", next.opens(STUDIO))
        assertEquals(
            what,
            setOf(MAC),
            next.profiles.delete(setOf(MAC, "one that it does not know")),
        )
        assertEquals(what, emptyList<String>(), with("tulips"))
        assertTrue(what, its.exists())
        for (place in listOf(data, cache)) File(place, "Profile 1").deleteRecursively()
        its.delete()
        list.delete()
    }

    @Test
    fun `where WebView's list cannot be read nothing goes and nothing is said to be gone`() {
        val ways =
            mapOf<String, () -> Unit>(
                "no list" to { list.delete() },
                "a folder in its place" to { list.delete() && list.mkdirs() },
                "empty" to { list.writeText("") },
                "a half" to { list.writeText(list.readText().dropLast(9)) },
                "no profiles in it" to { list.writeText("{}") },
                "another form" to
                    { list.writeText("""{"profile":{"list":{"$STUDIO":"Profile 1"}}}""") },
                "names alone" to { list.writeText("""{"profile":{"list":["$STUDIO","$MAC"]}}""") },
            )
        for ((what, spoils) in ways) assertNotSure(what) { spoils() }
    }

    @Test
    fun `nor where the list is not the one that WebView goes by`() {
        val (studio, mac) = listOf(STUDIO to "Profile 1", MAC to "Profile 2")
        val lists =
            mapOf(
                "fewer" to listOf(studio),
                "none" to emptyList(),
                "more" to listOf(studio, mac, "a third" to "Profile 3"),
                "others" to listOf(studio, "a third" to "Profile 2"),
                "one twice" to listOf(studio, mac, STUDIO to "Profile 9"),
                "a folder that is named otherwise" to listOf(studio, MAC to "Second"),
                "a folder elsewhere" to listOf(studio, MAC to "../Profile 2"),
            )
        for ((what, now) in lists) assertNotSure(what) { ScriptedProfiles.write(list, now, 2) }
    }

    @Test
    fun `nor where WebView does not say which it knows, or fails`() {
        assertNotSure("no answer") { it.answers = { null } }
        assertNotSure("a failure") { it.answers = { error("no answer about $STUDIO") } }
    }

    @Test
    fun `nor where WebView names none, but its list does or cannot be read`() {
        val lists =
            mapOf(
                "it names two" to null,
                "it is empty" to "",
                "its profiles have another form" to """{"profile":["$STUDIO","$MAC"]}""",
                "its names have another form" to """{"profile":{"list":{"$STUDIO":"Profile 1"}}}""",
            )
        for ((what, now) in lists) {
            assertNotSure(what) {
                if (now != null) list.writeText(now)
                it.answers = { emptySet() }
            }
        }
    }

    @Test
    fun `a list that is not there yet names none, whatever else WebView has written`() {
        val lists =
            listOf(
                """{"other":1}""",
                """{"other":1,"profile":{"counter":1}}""",
                """{"other":1,"profile":{"counter":1,"list":[]}}""",
            )
        for (now in lists) {
            File(data, "Profile 1/Local Storage/kept").put("lilies")
            list.writeText(now)
            val next = Process()
            assertNull(now, next.opens(MAC))
            assertEquals(now, true, next.profiles.isSure)
            assertEquals(now, emptyList<String>(), with("lilies"))
        }
        assertEquals(emptyList<String>(), said())
    }

    @Test
    fun `what cannot be deleted is not said to be gone, until a start can`() {
        lost(STUDIO, "roses")
        val holds = File(data, "Profile 1/Local Storage")
        assertTrue(holds.setWritable(false))
        try {
            val next = Process()
            assertEquals(emptySet<String>(), next.profiles.delete(setOf(STUDIO)))
            assertEquals(false, next.profiles.isSure)
            assertEquals(said().toString(), 1, said().size)
        } finally {
            assertTrue(holds.setWritable(true))
        }
        val next = Process()
        assertEquals(setOf(STUDIO), next.profiles.delete(setOf(STUDIO)))
        assertEquals(emptyList<String>(), with("roses"))
    }

    @Test
    fun `only folders go, only by that very name, and never what a link leads to`() {
        val elsewhere = temporary.newFolder("elsewhere")
        val kept = File(elsewhere, "kept").apply { put("the user's") }
        // One in the place of such a folder, one to a folder and one to a file inside one that goes.
        val inPlace = Files.createSymbolicLink(File(data, "Profile 3").toPath(), elsewhere.toPath())
        File(data, "Profile 4/kept").put("lilies")
        val inside = listOf("folder" to elsewhere, "file" to kept)
        for ((name, target) in inside) {
            Files.createSymbolicLink(File(data, "Profile 4/$name").toPath(), target.toPath())
        }
        val file = File(cache, "Profile 5").apply { put("no folder") }
        val deeper = File(data, "Default/Profile 6/kept").apply { put("its own") }
        val before = all().filterNot { "Profile 4" in it }.toSet()

        val process = Process()
        process.profiles.areReady()
        assertEquals(true, process.profiles.isSure)
        assertFalse(File(data, "Profile 4").exists())
        assertEquals(before, all())
        assertTrue(Files.isSymbolicLink(inPlace))
        assertEquals("the user's", kept.readText())
        assertTrue(file.isFile && deeper.isFile)
    }

    private companion object {
        const val STUDIO = "5e0f-studio"
        const val MAC = "9b20-mac"
    }
}
