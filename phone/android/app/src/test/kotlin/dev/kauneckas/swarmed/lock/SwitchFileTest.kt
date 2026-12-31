package dev.kauneckas.swarmed.lock

import dev.kauneckas.swarmed.page.BESIDE
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What the lock's switch is after each thing that can be, or become, of its file. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class SwitchFileTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val file get() = File(temporary.root, "lock")
    private val switch get() = SwitchFile(file)

    @Test
    fun `without a file it is on, and nobody has read anything`() {
        assertEquals(KeptSwitch(isOn = true, knowsNoScreenLock = false), switch.read())
        assertFalse("to read makes none", file.exists())
    }

    @Test
    fun `what was written is there at the next start, each thing for itself`() {
        assertTrue(switch.turns(isOn = false))
        assertEquals(KeptSwitch(isOn = false), switch.read())
        assertTrue(switch.keepsNoScreenLock(knows = true))
        assertEquals(KeptSwitch(isOn = false, knowsNoScreenLock = true), switch.read())
        assertTrue(switch.turns(isOn = true))
        assertEquals(KeptSwitch(isOn = true, knowsNoScreenLock = true), switch.read())
        assertTrue(switch.keepsNoScreenLock(knows = false))
        assertEquals(KeptSwitch(), switch.read())
    }

    /** As the first version writes it: a later one has to read this for good. */
    @Test
    fun `the file is as it always was`() {
        switch.turns(isOn = false)
        switch.keepsNoScreenLock(knows = true)
        val fields = JSONObject(file.readText())
        assertEquals(setOf("lock", "knowsNoScreenLock"), fields.keys().asSequence().toSet())
        assertEquals("off", fields.get("lock"))
        assertEquals(true, fields.get("knowsNoScreenLock"))

        file.writeText("""{"lock":"off","knowsNoScreenLock":true}""")
        assertEquals(KeptSwitch(isOn = false, knowsNoScreenLock = true), switch.read())
    }

    @Test
    fun `whatever is damaged is on`() {
        val whole = """{"lock":"off"}"""
        val halves = whole.indices.map(whole::take)
        val others =
            listOf(
                "off",
                "\"off\"",
                "[\"off\"]",
                "null",
                "$whole}",
                "$whole$whole",
                """{"lock":"OFF"}""",
                """{"lock":"off "}""",
                """{"lock":false}""",
                """{"lock":null}""",
                """{"lock":{"lock":"off"}}""",
                """{"Lock":"off"}""",
                """{"was":{"lock":"off"}}""",
                "\u0000".repeat(whole.length),
            )
        for (text in halves + others) {
            file.writeText(text)
            assertTrue(text, switch.read().isOn)
        }
        file.writeText(whole)
        assertFalse(switch.read().isOn)
    }

    @Test
    fun `a damaged one can be turned off and on again`() {
        file.writeText("""{"lock":"o""")
        assertTrue(switch.turns(isOn = false))
        assertFalse(switch.read().isOn)
        assertTrue(switch.turns(isOn = true))
        assertTrue(switch.read().isOn)
    }

    @Test
    fun `what a newer app has in there stays`() {
        file.writeText("""{"after":{"minutes":1},"lock":"on"}""")
        assertTrue(switch.read().isOn)
        switch.turns(isOn = false)
        switch.keepsNoScreenLock(knows = true)
        val fields = JSONObject(file.readText())
        assertEquals(1, fields.getJSONObject("after").getInt("minutes"))
        assertFalse(switch.read().isOn)
    }

    @Test
    fun `where the disk takes nothing it says so, and is as it was`() {
        switch.turns(isOn = false)
        // Nothing can be written beside it, as on a full disk.
        File(file.path + BESIDE + "/in the way").mkdirs()
        assertFalse(switch.turns(isOn = true))
        assertFalse(switch.keepsNoScreenLock(knows = true))
        assertEquals(KeptSwitch(isOn = false), switch.read())
    }

    /** The phone lost its power while it wrote. */
    @Test
    fun `half of a write that lies beside it counts for nothing`() {
        File(file.path + BESIDE).writeText("""{"lock":"off"}""")
        assertTrue(switch.read().isOn)
        assertTrue(switch.turns(isOn = false))
        assertFalse(switch.read().isOn)
        assertFalse(File(file.path + BESIDE).exists())
    }
}
