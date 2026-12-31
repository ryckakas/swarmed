package dev.kauneckas.swarmed.notices

import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Before

/** The whole app with two hosts whose notices are on, and with a host and Google that are made up. */
internal open class HasNotices : ShowsHosts() {
    val google = MadeUpGoogle()
    val host = MadeUpHost(google)
    val notices get() = compose.app.now.notices
    val screen by lazy { StartsNotices(hosts) }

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
    var link = MutableStateFlow<Standing?>(null)
        private set

    /** Its link comes up, over which the app asks [host] about notices. */
    fun isLinked(known: KnownHost) {
        val on = on(known)
        link = MutableStateFlow(on.link.value)
        val now = Shown.OnHost(known, link, on.asks, pushes = host.by(Life()))
        compose.runOnUiThread { hosts.shows(now) }
        compose.waitForIdle()
    }

    fun stand(known: KnownHost = studio) = runBlocking { notices.stand(known.id).first() }

    fun disk(known: KnownHost) = hosts.kept.value.getValue(known.id)

    /** The user goes to Android's settings, does something there and comes back. */
    fun inSettings(does: () -> Unit) {
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        does()
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }
}
