package dev.kauneckas.swarmed.notices

import android.app.NotificationManager.IMPORTANCE_NONE
import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.pairing.ScriptedRust
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The notices of the whole app, with a host, Google and a page that are made up. */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
internal class NoticesTest : ShowsHosts() {
    private val google = MadeUpGoogle()
    private val host = MadeUpHost(google)
    private val notices get() = compose.app.now.notices
    private val screen by lazy { StartsNotices(hosts) }

    @Before
    fun `the library answers what Google does`() {
        compose.app.google.answers = { asked ->
            runBlocking {
                val got = google.by(Life()).address(asked) as AddressGot.Got
                notices.hears.address(asked.name, got.address)
            }
        }
        compose.runOnUiThread { screen.onScreen() }
        compose.waitForIdle()
    }

    /** Whether the host that is shown is connected. */
    private var link = MutableStateFlow<Standing?>(null)

    /** Its link comes up, over which the app asks [host] about notices. */
    private fun isLinked(known: KnownHost) {
        val on = on(known)
        link = MutableStateFlow(on.link.value)
        val now = Shown.OnHost(known, link, on.asks, pushes = host.by(Life()))
        compose.runOnUiThread { hosts.shows(now) }
        compose.waitForIdle()
    }

    private fun stand(known: KnownHost = studio) = runBlocking { notices.stand(known.id).first() }

    private fun pushes(
        said: Pushed,
        known: KnownHost = studio,
    ) = runBlocking {
        val rust = (compose.app.rust.value as Loaded.Ready).rust as ScriptedRust
        rust.readsPush = { said }
        val place = checkNotNull(disk(known).now.value.place)
        notices.hears.message(place.instance.name, ByteArray(0))
    }

    private fun disk(known: KnownHost) = hosts.kept.value.getValue(known.id)

    private fun turns(isOn: Boolean) =
        runBlocking { assertTrue(notices.turns(studio.id, isOn)) }.also { compose.waitForIdle() }

    /** The user goes to Android's settings, does something there and comes back. */
    private fun inSettings(does: () -> Unit) {
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        does()
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }

    private fun isSetUp() {
        turns(false)
        isLinked(studio)
        assertEquals(NoticesStand.Off, stand())
        turns(true)
        assertEquals(NoticesStand.On(emptySet()), stand())
    }

    @Test
    fun `turned on, the host is told where to send, and turned off nothing is left of it`() {
        isSetUp()
        val place = checkNotNull(disk(studio).now.value.place)
        assertEquals(place.address?.address, host.registered?.address)
        assertEquals(A_KEY, google.signers[host.registered?.address])
        assertEquals(SampleCame.Taken, runBlocking { notices.tries(studio.id) })

        pushes(screen.list(1, screen.roses, screen.hedge))
        pushes(screen.list(1, screen.roses), mac)
        assertEquals(3, screen.onScreen(studio).size)
        turns(false)
        assertEquals(emptyList<String>(), screen.said(studio))
        assertEquals("the other's stay", 1, screen.onScreen(mac).size)
        assertTrue("unregister ${place.instance.name}" in compose.app.google.log)
        assertEquals(null, host.registered)
        assertEquals(NoticesStand.Off, stand())
    }

    @Test
    fun `what the user chose in Android's settings counts once they are back`() {
        isSetUp()
        inSettings {
            screen.android.getNotificationChannel("finished").importance = IMPORTANCE_NONE
        }
        assertEquals(NoticesStand.On(setOf(WaitingKind.Finished)), stand())
        assertEquals(setOf(WaitingKind.Finished), host.registered?.off)
        inSettings { shadowOf(screen.android).setNotificationsEnabled(false) }
        assertEquals(NoticesStand.NoPermission, stand())
        assertEquals("it sends nothing then", WaitingKind.entries.toSet(), host.registered?.off)
    }

    @Test
    fun `without a link it is set up later, and one that is gone asks nobody`() {
        turns(false)
        turns(true)
        assertEquals(NoticesStand.NotConnected, stand())
        assertEquals(SampleCame.NotAsked, runBlocking { notices.tries(studio.id) })
        isLinked(studio)
        assertEquals(NoticesStand.On(emptySet()), stand())
        compose.runOnUiThread { link.value = Standing.Reaching(null) }
        compose.waitForIdle()
        assertEquals(SampleCame.NotAsked, runBlocking { notices.tries(studio.id) })
        assertEquals("and stays on", NoticesStand.On(emptySet()), stand())
    }

    @Test
    fun `a host that is forgotten takes its notices with it, and its address`() {
        isSetUp()
        pushes(screen.list(1, screen.roses))
        val name = checkNotNull(disk(studio).now.value.place).instance.name
        runBlocking { disk(studio).change { it.forgotten() } }
        compose.waitForIdle()
        assertEquals(emptyList<String>(), screen.said())
        assertTrue("unregister $name" in compose.app.google.log)
    }

    @Test
    fun `what the page says of its host takes away what waits no more, while it is connected`() {
        isLinked(studio)
        pushes(screen.list(1, screen.roses, screen.hedge))
        pushes(screen.list(1, screen.fence), mac)
        draws(studio, colour = "#201828")
        page(studio).says("""{"type":"waiting","sessions":[12,40]}""")
        // The app reads it on a thread of its own, and goes by it on the main one.
        compose.waitUntil {
            compose.waitForIdle()
            screen.said(studio).none { "Trim the hedge" in it }
        }
        assertEquals("the line and the one", 2, screen.onScreen(studio).size)
        assertEquals("the other's stay", 1, screen.onScreen(mac).size)
        pushes(screen.list(2, screen.roses, screen.hedge, screen.fence))
        assertEquals("the page has none of the others", 2, screen.onScreen(studio).size)

        compose.runOnUiThread { link.value = Standing.Reaching(null) }
        compose.waitForIdle()
        pushes(screen.list(3, screen.roses, screen.hedge, screen.fence))
        assertTrue(screen.said(studio).any { "Paint the fence" in it })
    }

    @Test
    fun `who comes to a host sees what waits there, and is not told that something does`() {
        isLinked(studio)
        inSettings {
            pushes(Pushed.SomethingWaits, studio)
            pushes(Pushed.SomethingWaits, mac)
            assertEquals(2, screen.onScreen().size)
        }
        assertEquals(1, screen.onScreen(mac).size)
        assertEquals(emptyList<String>(), screen.said(studio))
        isLinked(mac)
        assertEquals(emptyList<String>(), screen.said())
    }
}
