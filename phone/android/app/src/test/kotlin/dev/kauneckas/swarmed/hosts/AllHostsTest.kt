package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Every host that the phone knows, in one order, whichever of them is shown. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class AllHostsTest : StartsHosts() {
    private val Started.names get() = hosts.all.value.map { it.name }

    private fun Started.shownNow(): KnownHost = onHost.host

    @Test
    fun `they are in the order of their names, whichever was paired or shown last`() =
        started { app ->
            assertEquals(emptyList<String>(), app.names)
            app.pairs(studio, "studio")
            app.pairs(mac, "Mac")
            app.pairs(MadeUpCode(3), "Rack")
            assertEquals(listOf("Mac", "Rack", "studio"), app.names)
            app.pairs(studio)
            assertEquals("studio", app.shownNow().name)
            assertEquals(listOf("Mac", "Rack", "studio"), app.names)
            val next = Started(this)
            runCurrent()
            val again =
                app.hosts.all.value
                    .map { it.copy(pairing = 0) }
            assertEquals("at the next start too", again, next.hosts.all.value)
        }

    @Test
    fun `two of one name keep their places, whichever is shown`() =
        started { app ->
            val codes = (1..4).map(::MadeUpCode)
            codes.forEach { app.pairs(it) }
            val order =
                app.hosts.all.value
                    .map { it.id }
            assertEquals(codes.map { HostId(it.host.id) }.toSet(), order.toSet())
            for (code in codes) {
                app.pairs(code)
                assertEquals(HostId(code.host.id), app.shownNow().id)
                assertEquals(
                    order,
                    app.hosts.all.value
                        .map { it.id },
                )
            }
        }

    @Test
    fun `another name and colour are in there at once, and take it to its new place`() =
        started { app ->
            val host = app.pairs(studio)
            app.pairs(mac, "Mac")
            app.hosts.describe(host.id, "Attic", HostColour.Berry)
            assertEquals(listOf("Attic", "Mac"), app.names)
            assertEquals(
                HostColour.Berry,
                app.hosts.all.value
                    .first()
                    .colour,
            )
        }

    @Test
    fun `one that is only asked is not in there, and one that says not paired stays`() =
        started { app ->
            app.pairs(studio)
            app.tries(mac).numberCame("Mac")
            assertEquals(listOf("Studio"), app.names)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            assertEquals(listOf("Studio" to Stands.NotPaired), app.stand())
            val next = Started(this)
            runCurrent()
            assertEquals(listOf("Studio" to Stands.NotPaired), next.stand())
        }

    @Test
    fun `what is said of the host that is shown is in there by then`() =
        started { app ->
            val seen = everyShown(app)
            app.pairs(studio)
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            app.pairs(studio)
            app.hosts.describe(app.shownNow().id, "Attic", HostColour.Berry)
            runCurrent()
            val stood = seen.map { (shown, _) -> shown.name to shown.stands }
            val expected =
                listOf(
                    "Studio" to Stands.Paired,
                    "Studio" to Stands.NotPaired,
                    "Studio" to Stands.Paired,
                    "Attic" to Stands.Paired,
                )
            assertEquals(expected, stood)
            for ((shown, all) in seen) assertEquals(listOf(shown), all)
        }

    @Test
    fun `a link that comes up has it told once what the host said, and when`() =
        started { app ->
            app.pairs(studio)
            val told = mutableListOf<List<KnownHost>>()
            backgroundScope.launch { app.hosts.all.toList(told) }
            runCurrent()
            assertEquals(listOf(null to null), told.map { it.single().said to it.single().reached })
            app.rust.links
                .single()
                .says(up)
            runCurrent()
            assertEquals(2, told.size)
            val host = told.last().single()
            assertEquals(HostSaid("0.4.40", listOf(1u)), host.said)
            assertEquals(now, host.reached)
        }

    private fun Started.stand() = hosts.all.value.map { it.name to it.stands }

    /** Each host as it is shown, with what [Hosts.all] has at that very moment. */
    private fun TestScope.everyShown(app: Started): List<Pair<KnownHost, List<KnownHost>>> {
        val seen = mutableListOf<Pair<KnownHost, List<KnownHost>>>()
        backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) {
            app.hosts.shown.collect { now ->
                if (now is Shown.OnHost) seen += now.host to app.hosts.all.value
            }
        }
        return seen
    }
}
