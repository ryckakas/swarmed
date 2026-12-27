package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.toList
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the shown host hands out for its page. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class MayAskTest : StartsHosts() {
    private val press = Press("7788778877887788", "9900990099009900")

    @Test
    fun `a page asks over the link of the host that is shown, whatever it is called by then`() =
        started { app ->
            val host = app.pairs(studio)
            val link = app.rust.links.single()
            val line = Heard.Line("{}")
            link.answers = { AskFailed.TooLarge }
            link.comesOf = { CameOf.AnotherRun }
            link.tells = flowOf(line)
            val asks = app.onHost.asks
            app.hosts.describe(host.id, "Another name", HostColour.Berry)
            assertSame(asks, app.onHost.asks)
            assertEquals(AskFailed.TooLarge, asks.ask(Request.listing()))
            assertEquals(CameOf.AnotherRun, asks.cameOf(press))
            assertEquals(listOf(line), asks.events.toList())
        }

    @Test
    fun `without a link nothing is sent`() =
        started { app ->
            app.pairs(studio)
            app.rust.links
                .single()
                .says(revoked)
            val asks = app.onHost.asks
            assertEquals(AskFailed.NotSent, asks.ask(Request.listing()))
            assertEquals(CameOf.NotSent, asks.cameOf(press))
            assertEquals(listOf(AskFailed.NotSent), asks.events.toList())
        }
}
