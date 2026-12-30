package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a host said of its version, from the link that heard it to the next start of the app. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class HostSaidTest : StartsHosts() {
    private val began = now
    private val lost = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
    private val said = HostSaid("0.4.40", listOf(1u))
    private val tooNew =
        Standing.Over(ReachFailed.VersionsDoNotFit(Side.App, "2.0.0", listOf(3u, 2u)))

    private val Started.link get() = rust.links.single()

    private fun Started.known(code: MadeUpCode = studio) =
        hosts.all.value.single { it.id == code.id() }

    private fun Started.knows(code: MadeUpCode = studio) = known(code).run { said to reached }

    private fun TestScope.says(
        app: Started,
        standing: Standing,
    ) {
        app.link.says(standing)
        runCurrent()
    }

    @Test
    fun `it is there as the link comes up, after it is lost and at the next start`() =
        started { app ->
            app.pairs(studio)
            says(app, lost)
            assertEquals(null to null, app.knows())
            says(app, up)
            assertEquals(said to began, app.knows())
            assertEquals(began, studio.kept()?.answeredAt)
            now += HOUR
            says(app, lost)
            assertEquals(said to began + HOUR, app.knows())
            val next = Started(this)
            runCurrent()
            assertEquals(said to began + HOUR, next.knows())
        }

    @Test
    fun `another version over a link that was never seen to be down takes its place`() =
        started { app ->
            app.pairs(studio)
            says(app, up)
            now += HOUR
            says(app, Standing.Up(up.welcome, Way.Direct))
            assertEquals("the same is not written again", said to began, app.knows())
            says(app, Standing.Up(Welcome("0.5.0", listOf(2u, 1u), null), Way.Relay))
            assertEquals(HostSaid("0.5.0", listOf(2u, 1u)) to began + HOUR, app.knows())
        }

    @Test
    fun `it is kept too where the two do not fit, and that was the last answer then`() =
        started { app ->
            app.pairs(studio)
            says(app, up)
            says(app, lost)
            now += HOUR
            says(app, tooNew)
            assertEquals(HostSaid("2.0.0", listOf(3u, 2u)) to began + HOUR, app.knows())
            assertEquals(began + HOUR, app.onHost.answered.value)
            assertEquals("no link was up", began, studio.kept()?.answeredAt)
            assertEquals(began + HOUR, Started(this).onHost.answered.value)
        }

    @Test
    fun `it stays with a host as another is shown, and as it is paired with anew`() =
        started { app ->
            app.pairs(studio)
            says(app, up)
            app.pairs(mac, "Mac")
            runCurrent()
            assertEquals(said, app.known().said)
            assertNull(app.known(mac).said)
            app.pairs(studio)
            assertEquals(said, app.known().said)
        }

    @Test
    fun `the list goes by it though the disk does not take it yet`() =
        started { app ->
            app.pairs(studio)
            val full = studio.blocked()
            says(app, up)
            assertEquals(said to began, app.knows())
            assertNull(studio.kept()?.said)
            full.freed()
            says(app, lost)
            assertEquals(said, studio.kept()?.said)
        }

    @Test
    fun `nothing of it is left of a host that says not paired, or that the user removes`() =
        started { app ->
            for (code in listOf(studio, mac)) {
                app.pairs(code)
                says(app, up)
                assertNotNull(code.kept()?.said)
            }
            says(app, revoked)
            app.hosts.unpair(studio.id())
            runCurrent()
            for (code in listOf(studio, mac)) {
                val left = checkNotNull(code.kept()).written()
                assertFalse(left, "said" in JSONObject(left).keys().asSequence())
                assertFalse(left, "0.4.40" in left)
            }
            assertEquals(null to null, app.knows(mac))
        }

    private val written =
        paired()
            .heard(
                at = 5,
                said,
                wasUp = true,
            ).heard(at = 9, said, wasUp = false)
            .written()

    private fun paired() =
        Entry
            .of(studio.id())
            .described("Studio", HostColour.Violet)
            .paired(ByteArray(60) { 1 }, listOf("https://one.example"), shown = 3, fresh = "a")

    private fun reads(change: JSONObject.() -> Unit): Entry =
        Entry.read(JSONObject(written).apply(change).toString())

    @Test
    fun `an older app wrote none of it, and what a newer one has in it as well stays`() {
        val old = reads { remove("said") }
        assertNull(old.known().said)
        assertEquals("when it answered is known all the same", 5L, old.known().reached)

        val newer = reads { getJSONObject("said").put("later", "words") }
        assertEquals(said, newer.said)
        val next =
            JSONObject(newer.heard(at = 11, HostSaid("0.5.0", emptyList()), wasUp = true).written())
        val expected = """{"version":"0.5.0","speaks":[],"at":11,"later":"words"}"""
        assertEquals(JSONObject(expected).toMap(), next.getJSONObject("said").toMap())
        assertEquals(HostSaid("0.5.0", emptyList()), Entry.read("$next").said)
    }

    private fun JSONObject.toMap() = keys().asSequence().associateWith { "${get(it)}" }

    @Test
    fun `what cannot be read of it counts as never heard, and does not cost the host`() {
        val bad =
            listOf<JSONObject.() -> Unit>(
                { put("said", "words") },
                { put("said", JSONArray()) },
                { put("said", JSONObject.NULL) },
                { getJSONObject("said").remove("version") },
                { getJSONObject("said").put("version", 4) },
                { getJSONObject("said").remove("speaks") },
                { getJSONObject("said").put("speaks", 1) },
            ) +
                listOf("-1", "1.5", "4294967296", "\"1\"", "null", "[1]").map { speaks("[1, $it]") }
        for (change in bad) {
            val entry = reads(change)
            assertNull(entry.written(), entry.said)
            assertEquals("Studio", entry.known().name)
            assertEquals(Stands.Paired, entry.known().stands)
            // The next link says it anew.
            assertEquals(said, entry.heard(at = 12, said, wasUp = true).said)
        }
        assertEquals(listOf(UInt.MAX_VALUE), reads(speaks("[4294967295]")).said?.speaks)
    }

    private fun speaks(numbers: String): JSONObject.() -> Unit =
        { getJSONObject("said").put("speaks", JSONArray(numbers)) }

    private companion object {
        const val HOUR = 3_600_000L
    }
}
