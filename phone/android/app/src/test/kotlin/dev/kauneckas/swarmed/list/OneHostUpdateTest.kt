package dev.kauneckas.swarmed.list

import android.os.SystemClock
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.hostVersion
import dev.kauneckas.swarmed.hosts.HostSaid
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.everyFit
import dev.kauneckas.swarmed.hosts.speaks
import dev.kauneckas.swarmed.paragraphs
import dev.kauneckas.swarmed.pressSpoken
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Behind the three dots of a host: which of the two has to be updated, why, and how that is done. */
@RunWith(RobolectricTestRunner::class)
// High enough for all of the words, which are told from the buttons by being above them.
@Config(application = ScriptedApp::class, qualifiers = "w411dp-h1400dp-port-notnight")
class OneHostUpdateTest : ShowsHosts() {
    private val behind = listOf(Fit.Behind(Side.App), Fit.Behind(Side.Host))
    private val apart = listOf(Fit.Apart(Side.App), Fit.Apart(Side.Host))
    private val headings =
        listOf(
            "Update this app in time",
            "Update Swarmed on the host in time",
            "Update this app",
            "Update Swarmed on the host",
        )
    private val how = mapOf(Side.App to APP_HOW, Side.Host to HOST_HOW)
    private val ours get() = "This app is version ${hostVersion(compose.app.version)}."

    @Before
    fun theMacIsShown() {
        SystemClock.setCurrentTimeMillis(NOW)
        shows(studio)
        draws(studio, "#201828")
        shows(mac)
        draws(mac, "#ffffff")
        opensList()
    }

    private fun KnownHost.last(
        fit: Fit,
        version: String = "0.4.41",
        at: Long = NOW,
    ) = copy(said = HostSaid(version, fit.speaks()), reached = at)

    /** What the screen of this host says below what the user can change there. */
    private fun saysOf(host: KnownHost): List<String> {
        compose.pressSpoken("More about ${host.name}, Blue")
        compose.assertOn(host.name)
        return below()
    }

    private fun below(): List<String> {
        compose.waitForIdle()
        val all = compose.paragraphs()
        val first = all.indexOfFirst { it in headings }
        return if (first < 0) emptyList() else all.drop(first).takeWhile { it != "Done" }
    }

    private fun knows(host: KnownHost) {
        hosts.knows(host)
        compose.waitForIdle()
    }

    @Test
    fun `of a host that is not shown it says what was so as it last answered, and no more`() {
        val reasons =
            listOf(
                "It works with the Swarmed that the host had when it last answered. " +
                    "A later update there ends that.",
                "The Swarmed that the host had when it last answered works with this app. " +
                    "If it was not updated since, a later version of this app will end that.",
                "It is too old for the Swarmed that the host had when it last answered.",
                "The Swarmed that the host had when it last answered is too old for this app. " +
                    "It may have been updated since.",
            )
        for ((place, fit) in (behind + apart).withIndex()) {
            knows(studio.last(fit))
            val says = saysOf(studio)
            assertEquals(headings[place], says[0])
            assertEquals(reasons[place], says[1])
            assertTrue(says[2], says[2].startsWith("It last answered at about "))
            assertEquals("It ran Swarmed 0.4.41 then. $ours", says[3])
            assertEquals(how[if (place % 2 == 0) Side.App else Side.Host], says[4])
            assertEquals(5, says.size)
            assertFalse("$says", says.any { " now" in it })
            compose.app.list.back()
        }
    }

    @Test
    fun `the time has its day unless that is today, and a version that is none is not said`() {
        knows(studio.last(Fit.Behind(Side.App), "9.9 from get.example", at = 1_710_000_000_000))
        val says = saysOf(studio)
        assertTrue(says[2], says[2].startsWith("It last answered on ") && "2024" in says[2])
        assertEquals(ours, says[3])
        assertFalse("$says", says.any { "get.example" in it })
    }

    @Test
    fun `there is nothing of it where neither has to be updated, or nothing is known`() {
        val none =
            listOf(
                studio,
                studio.last(Fit.Fits),
                studio.last(Broke("fits.rs:1")),
                studio.copy(stands = Stands.NotPaired),
            )
        for (host in none) {
            knows(host)
            assertEquals(emptyList<String>(), saysOf(studio))
            compose.app.list.back()
        }
    }

    @Test
    fun `it goes by what is known of the host now, and not as its screen was opened`() {
        assertEquals(emptyList<String>(), saysOf(studio))
        knows(studio.last(Fit.Behind(Side.App)))
        assertEquals("Update this app in time", below().first())
        knows(studio.last(Fit.Fits))
        assertEquals(emptyList<String>(), below())
    }

    @Test
    fun `of the host that is connected it says what is so now, and its link's words come last`() {
        val reasons =
            listOf(
                "It works with this host now. A later update of Swarmed there will end that.",
                "It works with this app now. A later version of this app will end that.",
            )
        for ((place, fit) in behind.withIndex()) {
            // What is kept is of before, and what it says over the link counts.
            val up = link(Standing.Up(Welcome("0.5.0", fit.speaks(), page), Way.Relay))
            compose.runOnUiThread { hosts.shows(up) }
            val says = saysOf(mac)
            val expected =
                listOf(
                    headings[place],
                    reasons[place],
                    ours,
                    how.getValue(fit.older),
                    "Connected through a relay",
                    "The host runs Swarmed 0.5.0.",
                )
            assertEquals(expected, says)
            compose.app.list.back()
        }
    }

    @Test
    fun `of the shown host that does not answer it says the time and each version once`() {
        for (fit in behind + apart) {
            compose.runOnUiThread { hosts.shows(link(noAnswer, fit)) }
            val says = saysOf(mac)
            assertEquals("$says", 1, says.count { it.startsWith("It last answered") })
            assertEquals("$says", 1, says.count { "Swarmed 0.4.41" in it })
            assertEquals("$says", says.distinct(), says)
            assertTrue("$says", says.indexOf("The host does not answer") > 3)
            compose.app.list.back()
        }
    }

    @Test
    fun `where the link's own words say to update there is no second word on it`() {
        for (fit in behind + apart) {
            for (older in Side.entries) {
                val why = ReachFailed.VersionsDoNotFit(older, "0.4.41", fit.speaks())
                for (standing in listOf(Standing.Over(why), refused)) {
                    compose.runOnUiThread { hosts.shows(link(standing, fit)) }
                    val says = saysOf(mac)
                    assertEquals("$says", 1, says.count { it in headings })
                    assertEquals("$says", says.distinct(), says)
                    compose.app.list.back()
                }
            }
        }
        assertEquals(6, everyFit.size)
    }

    private val page get() = (on(mac).link.value as Standing.Up).welcome.ui
    private val noAnswer = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
    private val refused = Standing.Reaching(ReachFailed.NotReached(Unreached.RelayRefuses))

    /** The Mac over this link, of which the app has kept that it [last] was like this. */
    private fun link(
        standing: Standing,
        last: Fit = Fit.Fits,
    ): Shown.OnHost {
        val host = mac.last(last)
        val before = on(host, standing)
        return Shown.OnHost(host, before.link, before.asks, MutableStateFlow(host.reached))
    }

    private companion object {
        const val NOW = 1_800_000_000_000
        const val APP_HOW =
            "Build a newer app on a computer and install it over this one. Your hosts stay. " +
                "phone/README.md in Swarmed's repository says how."
        const val HOST_HOW =
            "Swarmed.app on that computer installs a new version when you quit it, or at once " +
                "from its About. Running the install script again does it too. If that computer " +
                "runs \u201cswarmed serve\u201d without the app, build the newer version there " +
                "from Swarmed's repository and start it again."
    }
}
