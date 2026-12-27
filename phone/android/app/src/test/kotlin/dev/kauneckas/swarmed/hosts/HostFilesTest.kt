package dev.kauneckas.swarmed.hosts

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
import org.robolectric.shadows.ShadowLog
import java.io.File
import java.util.Base64

/** What a host's file holds, and that a write is there whole or not at all. */
@RunWith(RobolectricTestRunner::class)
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
        Entry.of(id).described("Studio", HostColour.Violet).paired(key, relays, shown = 3)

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
        assertTrue(files.delete(id))
        assertEquals(emptyList<Entry>(), files.read())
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
        val new = paired.unpaired().written()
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
        assertFalse(files.write(paired.unpaired()))
        inTheWay.parentFile?.deleteRecursively()
        assertEquals(old, file().readText())
    }

    /** #861 adds relays to a host, and an older app must not lose them. */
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
                { it.unpaired() },
                { it.paired(other, relays, shown = 9) },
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

    @Test
    fun `neither a path nor a text says which host it is`() {
        val some = HostId(ByteArray(32) { it.toByte() })
        files.write(Entry.of(some).paired(key, relays, shown = 1))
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
        files.write(read().unpaired())
        assertEquals("teal", JSONObject(file().readText()).getString("colour"))
    }
}
