package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import kotlin.time.Duration.Companion.hours
import kotlin.time.Duration.Companion.minutes

/** Where a host is looked for, once it named other relays over its link. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class NamedRelaysTest : StartsHosts() {
    private val elsewhere = listOf("https://moved.example", "https://more.example")

    private fun MadeUpLink.namesElsewhere() = names(*elsewhere.toTypedArray())

    @Test
    fun `relays that a host names over its link are kept, and nothing else changes`() =
        started { first ->
            first.pairs(mac, "Mac")
            first.pairs(studio)
            val file = File(folder, folder.fileOf(studio))
            val before = JSONObject(file.readText()).put("later", "words")
            file.writeText(before.toString())
            val other = mac.kept()?.written()

            val app = Started(this)
            val link = app.rust.links.single()
            link.says(up)
            val shown = app.onHost
            link.namesElsewhere()
            assertSame(shown, app.onHost)
            assertEquals(up, shown.link.value)
            assertSame(link, app.rust.links.single())
            before.put("relays", JSONArray(elsewhere)).put("answered_at", now)
            assertEquals(before.toString(), studio.kept()?.written())
            assertEquals(other, mac.kept()?.written())

            val next = Started(this)
            assertEquals("Studio", next.onHost.host.name)
            assertEquals(
                elsewhere,
                next.rust.links
                    .single()
                    .host.relays,
            )
        }

    /** The next link begins before they are kept, and has to be listened to all the same. */
    @Test
    fun `relays that are named right as a link ends are kept, and those the next one hears`() =
        started { app ->
            app.pairs(studio)
            val old = app.rust.links.single()
            old.ends()
            runCurrent()
            old.namesElsewhere()
            app.hosts.tryAgain()
            val link = app.rust.links.single()
            assertNotSame(old, link)
            assertEquals(studio.host.relays, link.host.relays)
            runCurrent()
            assertEquals(elsewhere, studio.kept()?.relays)

            val third = "https://third.example"
            link.names(third)
            runCurrent()
            assertEquals(listOf(third), studio.kept()?.relays)
            link.ends()
            runCurrent()
            app.hosts.tryAgain()
            assertEquals(
                listOf(third),
                app.rust.links
                    .single()
                    .host.relays,
            )
        }

    /** A forgotten host has none, or it could be asked for again. */
    @Test
    fun `relays that are named right before the phone is not paired any more go with the rest`() =
        started { app ->
            app.pairs(studio)
            val link = app.rust.links.single()
            link.namesElsewhere()
            link.says(revoked)
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertTrue(checkNotNull(studio.kept()).isForgotten)
        }

    /** Also if the code names the relays that the old link began with: the host is back there. */
    @Test
    fun `relays named over an old link do not take the place of those in a newer code`() {
        for (code in listOf(studio, MadeUpCode(1, "https://newest.example"))) {
            started { app ->
                app.pairs(studio)
                val old = app.rust.links.single()
                val attempt = app.tries(code)
                old.namesElsewhere()
                attempt.phone.pair(code, "a phone")
                assertTrue(attempt.paired() is Saved.Yes)
                runCurrent()
                assertEquals(code.host.relays, studio.kept()?.relays)

                app.rust.links
                    .single()
                    .namesElsewhere()
                runCurrent()
                assertEquals("the new link is listened to", elsewhere, studio.kept()?.relays)
                studio.forget()
            }
        }
    }

    /** Only a yes makes a code the newer word on where the host is. */
    @Test
    fun `relays named over a link that a failed try ended are kept, not those of its code`() =
        started { app ->
            app.pairs(studio)
            val code = MadeUpCode(1, "https://newest.example")
            val attempt = app.tries(code)
            app.rust.links
                .single()
                .namesElsewhere()
            attempt.phone.pair(code, "a phone")
            attempt.failed(PairFailed.NotKnown)
            runCurrent()
            assertEquals(elsewhere, studio.kept()?.relays)
        }

    @Test
    fun `relays named under a try with the same host leave the key of a try`() =
        started { first ->
            first.pairs(studio)
            safe.opens = false
            val app = Started(this)
            val attempt = app.tries(studio)
            safe.opens = true
            attempt.failed(PairFailed.Stopped)
            val link = app.rust.links.single()
            app.tries(studio)
            link.namesElsewhere()
            runCurrent()
            val entry = checkNotNull(studio.kept())
            assertEquals(elsewhere, entry.relays)
            assertArrayEquals(attempt.key(), entry.opens(entry.askedKey))
        }

    @Test
    fun `a bug in the link's relays leaves those there were, and the link`() =
        started { app ->
            app.pairs(studio)
            val link = app.rust.links.single()
            link.says(up)
            val shown = app.onHost
            val before = studio.kept()?.written()
            link.tells(Broke("kept.rs:1"))
            assertSame(shown, app.onHost)
            assertEquals(up, shown.link.value)
            assertSame(link, app.rust.links.single())
            assertEquals(before, studio.kept()?.written())
        }

    /** So that the next try is another link. */
    private fun MadeUpLink.ends() =
        says(Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.1.0")))

    /** Has the disk take nothing of the host until it is [freed]. */
    private fun MadeUpCode.blocked(): File =
        File(folder, folder.fileOf(this) + ".new/x").apply { mkdirs() }

    private fun File.freed() = checkNotNull(parentFile).deleteRecursively()

    @Test
    fun `relays that the disk does not take count at once, and are on it as soon as it does`() =
        started { app ->
            val host = app.pairs(studio)
            val before = studio.kept()?.written()
            val disk = studio.blocked()
            val link = app.rust.links.single()
            link.says(up)
            val shown = app.onHost
            link.namesElsewhere()
            assertSame(shown, app.onHost)
            assertSame(link, app.rust.links.single())
            assertSame(Saved.Not, app.hosts.describe(host.id, "Mac", HostColour.Berry))
            link.ends()
            runCurrent()
            app.hosts.tryAgain()
            val next = app.rust.links.single()
            assertEquals(elsewhere, next.host.relays)
            advanceTimeBy(1.hours)
            assertEquals(before, studio.kept()?.written())

            disk.freed()
            advanceTimeBy(2.minutes)
            val after = JSONObject(checkNotNull(before)).put("relays", JSONArray(elsewhere))
            assertEquals("and nothing else is", after.toString(), studio.kept()?.written())
            assertSame(next, app.rust.links.single())

            folder.deleteRecursively()
            advanceTimeBy(1.hours)
            assertFalse("it is not written again", folder.exists())
        }

    @Test
    fun `relays that the disk did not take are on it with the next write of their host`() =
        started { app ->
            val host = app.pairs(studio)
            val disk = studio.blocked()
            app.rust.links
                .single()
                .namesElsewhere()
            runCurrent()
            disk.freed()
            app.hosts.describe(host.id, "Mac", HostColour.Berry)
            assertEquals("Mac", studio.kept()?.name)
            assertEquals(elsewhere, studio.kept()?.relays)

            folder.deleteRecursively()
            advanceTimeBy(1.hours)
            assertFalse("no try goes on", folder.exists())
        }

    @Test
    fun `a newer word takes the place of relays that the disk did not take`() {
        val newest = MadeUpCode(1, "https://newest.example")
        val named: suspend (Started) -> Unit = { app ->
            app.rust.links
                .single()
                .names(*newest.host.relays.toTypedArray())
        }
        val used: suspend (Started) -> Unit = { app -> app.pairs(newest) }
        for ((says, whileBlocked) in listOf(named to true, named to false, used to false)) {
            started { app ->
                app.pairs(studio)
                val disk = studio.blocked()
                app.rust.links
                    .single()
                    .namesElsewhere()
                runCurrent()
                if (!whileBlocked) disk.freed()
                says(app)
                runCurrent()
                disk.freed()
                repeat(2) {
                    advanceTimeBy(2.minutes)
                    assertEquals(newest.host.relays, studio.kept()?.relays)
                }
                studio.forget()
            }
        }
    }

    @Test
    fun `nothing is saved later of a host that is gone by then`() {
        val entries = Entries(HostFiles(folder))
        val asked = Entry.of(HostId(studio.host.id)).asked(ByteArray(1), elsewhere, at = 0)
        assertTrue(entries.save(asked))
        val disk = studio.blocked()
        assertFalse(entries.hold(asked.described("Studio", null)))
        assertFalse(entries.saveHeld())
        disk.freed()
        entries.endTry(asked.id)
        assertTrue("there is nothing left to try", entries.saveHeld())
        assertNull(studio.kept())
    }
}
