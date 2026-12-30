package dev.kauneckas.swarmed.hosts

import android.app.Application
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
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
import java.util.Base64

/** What a host's file holds, and that a write is there whole or not at all. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class HostFilesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private lateinit var folder: File
    private lateinit var files: HostFiles

    private val id = HostId(ByteArray(32) { 7 })
    private val key = ByteArray(60) { 1 }
    private val other = ByteArray(60) { 2 }
    private val relays = listOf("https://one.example", "https://two.example")

    private val paired =
        Entry
            .of(id)
            .described("Studio", HostColour.Violet)
            .paired(key, relays, shown = 3, fresh = "a-profile")
    private val forgotten = paired.forgotten(tried = null, at = 0)

    @Before
    fun setUp() {
        folder = File(temporary.root, "hosts")
        files = HostFiles(folder)
    }

    private fun file(): File = folder.listFiles().orEmpty().single()

    private fun read(): Entry = files.read().single()

    @Test
    fun `a host comes back as it was written`() {
        assertEquals(emptyList<Entry>(), files.read())
        assertTrue(files.write(paired.asked(other, listOf("https://new.example"), at = 5)))
        val read = read()
        assertEquals(id, read.id)
        assertEquals("a try changes nothing of a host that is kept", relays, read.relays)
        assertEquals("Studio", read.name)
        assertEquals(HostColour.Violet, read.colour)
        assertEquals(EntryStands.Paired, read.stands)
        assertEquals(3, read.shown)
        assertArrayEquals(key, read.key)
        assertArrayEquals(other, read.askedKey)
        assertEquals(5, read.askedAt)
        assertEquals("a-profile", read.profile)
        assertTrue(files.delete(id))
        assertEquals(emptyList<Entry>(), files.read())
    }

    @Test
    fun `a host that is found elsewhere is the same but for its relays`() {
        val before = paired.asked(other, relays, at = 5)
        val moved = listOf("https://new.example")
        val after = JSONObject(before.written()).put("relays", JSONArray(moved))
        assertEquals(after.toString(), before.foundAt(moved).written())
    }

    @Test
    fun `a host that is only asked is kept without a key that is its own`() {
        files.write(Entry.of(id).asked(key, relays, at = 5))
        val read = read()
        assertEquals(EntryStands.Asked, read.stands)
        assertEquals(relays, read.relays)
        assertNull(read.key)
        assertNull(read.colour)
        assertArrayEquals(key, read.askedKey)
        assertNull("nothing of it is left once the try is over", read.withoutTry())
    }

    /** As a phone may switch off at any moment: what is there is the old one, whole. */
    @Test
    fun `a write that breaks off at any point leaves the old one`() {
        files.write(paired)
        val old = file().readText()
        val beside = File(folder, file().name + ".new")
        val new = forgotten.written()
        for (length in 0..new.length) {
            beside.writeText(new.take(length))
            assertEquals(old, read().written())
            assertFalse("what is left of it is cleared away", beside.exists())
        }
    }

    @Test
    fun `a write that fails says so and leaves the old one`() {
        files.write(paired)
        val old = file().readText()
        // Nothing can be written where a folder is.
        val inTheWay = File(folder, file().name + ".new/x").apply { mkdirs() }
        assertFalse(files.write(forgotten))
        inTheWay.parentFile?.deleteRecursively()
        assertEquals(old, file().readText())
    }

    @Test
    fun `a write has the disk keep the new name, and stands without that`() {
        assertTrue(files.write(paired))
        // What is not synced says so in the log.
        assertEquals(emptyList<String>(), ShadowLog.getLogsForTag("Swarmed").map { it.msg })
        // Files can still be put in it then, but it cannot be opened.
        folder.setReadable(false)
        val written = files.write(forgotten)
        folder.setReadable(true)
        assertTrue(written)
        assertEquals(EntryStands.Unpaired, read().stands)
    }

    /** A later app may add a field, and one that is older must not lose it. */
    @Test
    fun `what this version does not know stays through every change`() {
        val more = JSONObject("""{"next": ["https://three.example"], "at": 9}""")
        files.write(paired)
        file().writeText(JSONObject(file().readText()).put("later", more).toString())
        val changes =
            listOf<(Entry) -> Entry?>(
                { it.asked(other, relays, at = 1) },
                { it.withoutTry() },
                { it.described("Mac", HostColour.Green) },
                { it.foundAt(relays) },
                { it.without(setOf("another-profile")) },
                { it.paired(other, relays, shown = 9, fresh = "fresh") },
            )
        for (change in changes) {
            files.write(checkNotNull(change(read())))
            assertEquals(more.toString(), JSONObject(file().readText()).get("later").toString())
        }
    }

    @Test
    fun `a file that cannot be read is left alone and the log has none of it`() {
        files.write(paired)
        val whole = file().readText()
        val name = file().name
        val bad =
            listOf(
                "",
                "secret words",
                whole.dropLast(1),
                JSONObject(whole).put("format", 2).toString(),
                JSONObject(whole).apply { remove("format") }.toString(),
                JSONObject(whole).put("stands", "secret words").toString(),
                JSONObject(whole).put("key", "secret words").toString(),
                JSONObject(whole).apply { remove("id") }.toString(),
            )
        for (text in bad) {
            File(folder, name).writeText(text)
            ShadowLog.clear()
            assertEquals(emptyList<Entry>(), files.read())
            assertEquals(text, file().readText())
            val said = ShadowLog.getLogsForTag("Swarmed").single()
            assertNull(said.throwable)
            assertTrue(said.msg, said.msg.startsWith("A host's file cannot be read and is left"))
            assertFalse(said.msg, "secret" in said.msg || "example" in said.msg)
        }
    }

    private fun Entry.fields(): Map<String, Any> =
        JSONObject(written()).run { keys().asSequence().associateWith { "${get(it)}" } }

    @Test
    fun `of a forgotten host stays what the user knows it by, and what is still to be deleted`() {
        val later = JSONObject(paired.written()).put("later", "words").put("answered_at", 9)
        val left =
            mapOf(
                "format" to "1",
                "id" to Base64.getEncoder().encodeToString(id.bytes()),
                "relays" to "[]",
                "name" to "Studio",
                "colour" to "violet",
                "stands" to "unpaired",
                "shown" to "3",
                "left" to """["a-profile"]""",
            )
        val read = Entry.read(Entry.read("$later").forgotten(tried = null, at = 7).written())
        assertEquals(left, read.fields())
        assertTrue(read.isForgotten)
        assertNull(read.profile)
        assertEquals(setOf("a-profile"), read.left)
        assertEquals("twice is as good as once", left, read.forgotten(null, at = 8).fields())
        assertEquals(left - "left", read.without(setOf("a-profile")).fields())
    }

    @Test
    fun `of a host that the user removed there is no key at all, and what is to be told of it`() {
        val later = JSONObject(paired.asked(other, relays, at = 5).written()).put("later", "words")
        val left =
            mapOf(
                "format" to "1",
                "id" to Base64.getEncoder().encodeToString(id.bytes()),
                "relays" to "[]",
                "name" to "Studio",
                "colour" to "violet",
                "stands" to "unpaired",
                "shown" to "0",
                "left" to """["a-profile"]""",
                "removed" to "may_be_listed",
            )
        val removed = Entry.read("$later").removed(isLeaving = true)
        assertTrue(removed.isLeaving)
        val read = Entry.read(removed.written())
        assertEquals(left, read.fields())
        assertFalse("nobody asks after a new start", read.isLeaving)
        assertFalse(read.isKnown)
        assertFalse(read.isOver)
        val settled = left + mapOf("removed" to "settled", "name" to "") - "colour"
        assertEquals("nobody needs its name any more", settled, read.settled().fields())
        assertFalse(read.settled().isOver)
        assertTrue(read.settled().without(setOf("a-profile")).isOver)
        assertFalse(read.without(setOf("a-profile")).isOver)
    }

    /** An app from before this one reads nothing of the new field, and all else as this one does. */
    @Test
    fun `an older app takes a host that the user removed for one that is not paired`() {
        val removed = paired.removed(isLeaving = false)
        for ((now, name) in listOf(removed to "Studio", removed.settled() to "")) {
            val word = checkNotNull(now.removed).word
            val old = Entry.read(JSONObject(now.written()).apply { remove("removed") }.toString())
            assertTrue(old.isForgotten)
            assertEquals(Stands.NotPaired, old.known().stands)
            assertEquals(name, old.known().name)
            assertEquals(setOf("a-profile"), old.left)

            // It keeps the field as it pairs with that host again, where it says nothing any more.
            val again =
                JSONObject(forgotten.paired(other, relays, shown = 4, fresh = "b").written())
            val read = Entry.read(again.put("removed", word).toString())
            assertTrue(read.isKnown)
            assertEquals(Stands.Paired, read.known().stands)
            assertNull(read.removed)
        }
    }

    @Test
    fun `a word of a later version on a removed host counts as that it may be listed`() {
        val text = JSONObject(forgotten.written()).put("removed", "teal").toString()
        assertEquals(Removed.MayBeListed, Entry.read(text).removed)
    }

    @Test
    fun `the key of a try stays as that of a try, with when it began`() {
        val tried = paired.forgotten(tried = key, at = 7)
        assertArrayEquals(key, tried.askedKey)
        assertEquals(7, tried.askedAt)
        assertNull(tried.key)
        assertTrue(tried.isForgotten)
        val unheard = paired.asked(other, relays, at = 5).forgotten(tried = null, at = 7)
        assertArrayEquals(other, unheard.askedKey)
        assertEquals(5, unheard.askedAt)
        assertNull(checkNotNull(unheard.withoutTry()).askedKey)
    }

    @Test
    fun `each pairing has a profile of its own, and pairing again with the same host has none`() {
        assertEquals("a-profile", paired.paired(other, relays, shown = 4, fresh = "b").profile)
        val again = forgotten.paired(other, relays, shown = 4, fresh = "b")
        assertEquals("b", again.profile)
        assertEquals("the old one is still to be deleted", setOf("a-profile"), again.left)
        assertNull(Entry.of(id).asked(key, relays, at = 5).profile)

        // From before there was such a field.
        val old = Entry.read(JSONObject(paired.written()).apply { remove("profile") }.toString())
        assertEquals(id.hashed(), old.profile)
        assertEquals(id.hashed(), old.known().profile)
        assertEquals(id.hashed(), old.paired(other, relays, shown = 4, fresh = "b").profile)
        assertEquals(setOf(id.hashed()), old.forgotten(tried = null, at = 0).left)
    }

    /** What there may be in the place of a host that is only asked, and what the app cannot read. */
    private fun strange(): List<String> {
        val whole = JSONObject(paired.written())
        return listOf("", "no host", whole.put("format", 2).put("later", "words").toString())
    }

    /** The bytes at [name], and that nothing but a try's own file lies beside it. */
    private fun setAside(name: String): String {
        val others = folder.listFiles().orEmpty().filter { it.name != name }
        return others.single().readText()
    }

    @Test
    fun `a try sets a file aside that it cannot read, and puts it back as it was`() {
        files.write(paired)
        val name = file().name
        val asked = Entry.of(id).asked(key, relays, at = 5)
        for (text in strange()) {
            File(folder, name).writeText(text)
            assertTrue(files.write(asked))
            assertEquals(text, setAside(name))
            assertTrue("a second write leaves it there", files.write(asked.described("Mac", null)))
            assertEquals(text, setAside(name))
            // As at a start of the app, however often: it is neither read nor cleared away.
            repeat(2) { assertEquals("Mac", read().name) }
            assertEquals(text, setAside(name))
            File(folder, name).writeText("what is left of a try")
            assertTrue(files.write(asked))
            assertEquals("the host is what stays", text, setAside(name))

            assertTrue(files.delete(id))
            assertEquals(name, file().name)
            assertEquals(text, file().readText())
            assertEquals(emptyList<Entry>(), files.read())
        }
    }

    /** It could not be read when the app started, as a disk may fail for a moment. */
    @Test
    fun `a try never takes the place of a host that is kept`() {
        files.write(paired)
        val whole = file().readText()
        assertTrue(files.write(Entry.of(id).asked(other, relays, at = 5)))
        assertEquals(EntryStands.Asked, read().stands)
        assertTrue(files.delete(id))
        assertEquals(whole, file().readText())
    }

    @Test
    fun `a yes takes the place of what was set aside`() {
        files.write(paired)
        val name = file().name
        for (text in strange()) {
            File(folder, name).writeText(text)
            files.write(Entry.of(id).asked(key, relays, at = 5))
            assertTrue(files.write(read().paired(key, relays, shown = 1, fresh = "fresh")))
            assertEquals(name, file().name)
            assertEquals(EntryStands.Paired, read().stands)
        }
    }

    @Test
    fun `a file that cannot be set aside stays, and the write fails`() {
        files.write(paired)
        val name = file().name
        File(folder, name).writeText("no host")
        val inTheWay = File(folder, "$name.aside/x").apply { mkdirs() }
        assertFalse(files.write(Entry.of(id).asked(key, relays, at = 5)))
        inTheWay.parentFile?.deleteRecursively()
        assertEquals(emptyList<Entry>(), files.read())
        assertEquals("no host", file().readText())
    }

    /** The app may die after a file was set aside and before the other has its place. */
    @Test
    fun `a file set aside for nothing has its place again at the next start`() {
        files.write(paired)
        val name = file().name
        for (text in strange() + paired.written()) {
            assertTrue(File(folder, name).delete())
            File(folder, "$name.aside").writeText(text)
            files.read()
            assertEquals(name, file().name)
            assertEquals(text, file().readText())
        }
        assertEquals("Studio", read().name)
    }

    @Test
    fun `neither a path nor a text says which host it is`() {
        val some = HostId(ByteArray(32) { it.toByte() })
        files.write(Entry.of(some).paired(key, relays, shown = 1, fresh = "fresh"))
        val hex = some.bytes().joinToString("") { "%02x".format(it) }
        val text = Base64.getEncoder().encodeToString(some.bytes())
        assertFalse(file().path.contains(hex, ignoreCase = true))
        assertFalse(file().path.contains(text.take(8)))
        assertEquals("HostId", some.toString())
        assertEquals("Entry(Paired)", read().toString())
        assertEquals("KnownHost(Paired)", paired.known().toString())
    }

    @Test
    fun `a colour of a later version shows as grey and is kept`() {
        files.write(paired)
        file().writeText(JSONObject(file().readText()).put("colour", "teal").toString())
        assertEquals(HostColour.Grey, read().known().colour)
        files.write(read().forgotten(tried = null, at = 0))
        assertEquals("teal", JSONObject(file().readText()).getString("colour"))
    }
}
