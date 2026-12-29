package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.everyStanding
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the user is to see a host's page, and when the app's own screen: the rule by itself. */
class SightTest {
    private val online = Network.There(1)
    private val silent = Standing.Reaching(ReachFailed.NotReached(Unreached.NoAnswer))
    private val start = Sight.Known(Standing.Reaching(null), online, isKept = true)

    /** What there is to see after each of [known], from the start of the app on. */
    private fun sees(vararg known: Sight.Known): List<Sight> =
        known.asList().runningFold(Sight()) { sight, now -> sight.next(now) }.drop(1)

    private fun pages(vararg known: Sight.Known): List<Boolean> = sees(*known).map { it.isPage }

    @Test
    fun `at the start the kept page is there at once, and stays while the first tries fail`() {
        assertEquals(
            listOf(true, true, true),
            pages(start.copy(link = null), start, start.copy(link = silent)),
        )
        assertFalse("not before one is kept", pages(start.copy(isKept = false)).single())
    }

    @Test
    fun `without a network the app's own screen is first, and the page comes only with a link`() {
        val unknown = start.copy(link = null, network = Network.Unknown)
        val offline = start.copy(network = Network.None)
        val tried = start.copy(link = silent)
        val up = start.copy(link = UP)
        assertEquals(
            listOf(false, false, false, false, true, true),
            pages(unknown, offline, start, tried, up, offline),
        )
    }

    @Test
    fun `after a while without a link the app says why, and only a link brings the page back`() {
        val late = start.copy(isLate = true)
        val seen = sees(start, late, late.copy(link = silent), late, late.copy(link = UP), late)
        assertEquals(listOf(true, false, false, false, true, true), seen.map { it.isPage })
        assertEquals(listOf(false, true, true, true, true, true), seen.map { it.saysWhy })
        assertTrue("it waits behind the screen", seen.all { it.isLoaded })
        assertTrue("nobody came from it", seen.none { it.leadsBack })
    }

    /** Whatever comes, in whichever order, as long as neither the host nor the user takes it away. */
    @Test
    fun `the two change places twice at most, and never once a link was up`() {
        val links = listOf(Standing.Reaching(null), silent, UP, Standing.Stopped, Broke("a"))
        val changes: List<(Sight.Known) -> Sight.Known> =
            links.map { link -> { now: Sight.Known -> now.copy(link = link) } } +
                listOf(
                    { now -> now.copy(network = Network.None) },
                    { now -> now.copy(network = online) },
                    { now -> now.copy(isLate = true) },
                )
        var most = 0

        fun goesOn(
            now: Sight.Known,
            sight: Sight,
            changed: Int,
            wasUp: Boolean,
            steps: Int,
        ) {
            most = maxOf(most, changed)
            if (steps == 0) return
            for (change in changes) {
                val next = change(now)
                val sees = sight.next(next)
                val isUp = wasUp || next.link is Standing.Up
                assertTrue("$next", sees.isPage || !isUp)
                val more = if (sees.isPage != sight.isPage) 1 else 0
                goesOn(next, sees, changed + more, isUp, steps - 1)
            }
        }

        for (isKept in listOf(true, false)) {
            for (network in listOf(online, Network.None)) {
                val first = start.copy(isKept = isKept, network = network)
                goesOn(first, Sight().next(first), changed = 0, wasUp = false, steps = STEPS)
            }
        }
        assertEquals(2, most)
    }

    @Test
    fun `once a link was up only what the host has said takes the page away`() {
        for (standing in everyStanding) {
            val isOver = standing is Standing.Over
            val after = sees(start.copy(link = UP), start.copy(link = standing)).last()
            assertEquals("$standing", !isOver, after.isPage)
            val offline = Sight.Known(standing, Network.None, isKept = true, isLate = true)
            assertEquals("$standing", !isOver, sees(start.copy(link = UP), offline).last().isPage)
        }
    }

    @Test
    fun `a page of a host that does not know the phone any more is closed, and no other is`() {
        for (standing in everyStanding) {
            val after = sees(start.copy(link = UP), start.copy(link = standing)).last()
            val isRevoked = standing == Standing.Over(ReachFailed.NotPaired)
            assertEquals("$standing", !isRevoked, after.isLoaded)
        }
    }

    @Test
    fun `after versions that did not fit the page comes back once a link is up`() {
        val over = Standing.Over(ReachFailed.VersionsDoNotFit(Side.Host, "0.3.0", listOf(0u)))
        assertEquals(
            listOf(true, false, false, false, true),
            pages(
                start.copy(link = UP),
                start.copy(link = over),
                start,
                start.copy(link = silent),
                start.copy(link = UP),
            ),
        )
    }

    @Test
    fun `whoever asked for the app's own screen stays there until they go back themselves`() {
        val up = start.copy(link = UP)
        val asked = up.copy(isAsked = true)
        val seen = sees(up, asked, asked.copy(link = silent, isLate = true), asked, up)
        assertEquals(listOf(true, false, false, false, true), seen.map { it.isPage })
        assertEquals(listOf(false, true, true, true, false), seen.map { it.leadsBack })
        assertTrue("with what was typed there", seen.all { it.isLoaded })
    }

    @Test
    fun `they find the page again also if they asked before there was a link`() {
        val asked = start.copy(isAsked = true)
        val late = start.copy(link = silent, isLate = true)
        val seen = sees(start, asked, late.copy(isAsked = true), late)
        assertEquals(listOf(true, false, false, true), seen.map { it.isPage })
        assertEquals(listOf(false, true, true, false), seen.map { it.leadsBack })
    }

    private companion object {
        /** Enough for each to come, and for one of them to come again after all others. */
        const val STEPS = 6
    }
}
