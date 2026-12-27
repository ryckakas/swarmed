package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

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
            before.put("relays", JSONArray(elsewhere))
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
            app.hosts.tryAgain()
            assertEquals(
                listOf(third),
                app.rust.links
                    .single()
                    .host.relays,
            )
        }

    @Test
    fun `relays that are named right before the phone is not paired any more are kept`() =
        started { app ->
            app.pairs(studio)
            val link = app.rust.links.single()
            link.namesElsewhere()
            link.says(revoked)
            assertEquals(Stands.NotPaired, app.onHost.host.stands)
            assertEquals(EntryStands.Unpaired, studio.kept()?.stands)
            assertEquals(elsewhere, studio.kept()?.relays)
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
    fun `relays that cannot be kept, and a bug, leave those there were and the link`() =
        started { app ->
            app.pairs(studio)
            val before = studio.kept()?.written()
            val link = app.rust.links.single()
            link.says(up)
            val shown = app.onHost
            val inTheWay = File(folder, folder.fileOf(studio) + ".new/x").apply { mkdirs() }
            link.namesElsewhere()
            runCurrent()
            inTheWay.parentFile?.deleteRecursively()
            link.tells(Broke("kept.rs:1"))
            assertSame(shown, app.onHost)
            assertEquals(up, shown.link.value)
            assertSame(link, app.rust.links.single())
            assertEquals(before, studio.kept()?.written())
            app.hosts.tryAgain()
            assertEquals(
                studio.host.relays,
                app.rust.links
                    .single()
                    .host.relays,
            )
        }
}
