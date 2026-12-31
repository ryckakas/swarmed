package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * That an app which Android kills between any two steps, and the next one too, still ends with one
 * address that works or with none, whatever it was at. [MadeUpHost] fails the test if it is told a dead
 * address, and [World.assertSetUp] if Google has one that nobody knows of any more.
 */
class KilledAnywhereTest {
    /**
     * Has [happens] go on for one step longer each time until it comes to its end, and the start after it
     * too. Then the app starts once more, and all has to be right.
     */
    private fun TestScope.eachDeath(
        before: World.() -> Unit = { setUp() },
        happens: World.(World.App) -> Unit,
        isRight: World.(why: String) -> Unit = { assertSetUp(it) },
    ) {
        var first = 0
        do {
            var second = 0
            val isFirstOver = eachSecond(first, { second++ }, before, happens, isRight)
            first++
            assertTrue("there is something to be killed at", second > 0)
        } while (isFirstOver)
        assertTrue("$first", first > FEWEST_STEPS)
    }

    /** Whether the first app was killed before it came to its end. */
    private fun TestScope.eachSecond(
        first: Int,
        second: () -> Int,
        before: World.() -> Unit,
        happens: World.(World.App) -> Unit,
        isRight: World.(why: String) -> Unit,
    ): Boolean {
        var isFirstOver: Boolean
        do {
            val steps = second()
            check(first + steps < MOST_STEPS) { "it does not come to an end" }
            val world = World(this).apply(before)
            val one = world.starts(first)
            world.happens(one)
            isFirstOver = one.life.wasKilled
            val other = world.starts(steps).linked()
            world.starts().linked()
            world.isRight("killed after $first and $steps")
        } while (other.life.wasKilled)
        return isFirstOver
    }

    @Test
    fun `as they are turned on`() =
        runTest {
            eachDeath(
                before = {},
                happens = { it.linked().turns(true) },
                isRight = { if (kept.isOn) assertSetUp(it) else assertNothingLeft(it) },
            )
        }

    @Test
    fun `as the host has another key`() =
        runTest {
            eachDeath(
                before = {
                    setUp()
                    host.key = ANOTHER_KEY
                },
                happens = { it.linked() },
            )
        }

    @Test
    fun `as the address is dead`() =
        runTest {
            eachDeath(
                before = {
                    setUp()
                    host.findsItDead()
                },
                happens = { it.linked() },
            )
        }

    /** The app is killed before it heard that the host took the address, which is dead by the next link. */
    @Test
    fun `and the address that the host took meanwhile is dead by then`() =
        runTest {
            var steps = 0
            var died: Int? = 0
            while (died != null) {
                val world = World(this)
                val app = world.starts(steps++).linked().turns(true)
                if (world.host.registered != null) world.host.findsItDead()
                world.starts().linked()
                if (world.kept.isOn) world.assertSetUp("killed after $steps")
                died = steps.takeIf { app.life.wasKilled }
            }
            assertTrue(steps > FEWEST_STEPS)
        }

    @Test
    fun `as a kind is turned off`() =
        runTest {
            val off = setOf(WaitingKind.Failed)
            eachDeath(
                happens = { it.linked().does { lets(AndroidLets(showAny = true, off = off)) } },
                isRight = {
                    assertSetUp(it)
                    assertEquals(it, emptySet<WaitingKind>(), host.registered?.off)
                },
            )
        }

    @Test
    fun `as they are turned off`() =
        runTest {
            eachDeath(
                happens = { it.linked().turns(false) },
                isRight = { if (kept.isOn) assertSetUp(it) else assertNothingLeft(it) },
            )
        }

    @Test
    fun `as a push could not be opened`() =
        runTest {
            eachDeath(happens = { it.hears { notesSpent("instance 1") }.linked() })
        }

    @Test
    fun `as the push service says another address`() =
        runTest {
            eachDeath(
                before = {
                    setUp()
                    google.changes("instance 1")
                },
                happens = {
                    val now = google.works.getValue("instance 1")
                    it.hears { notesAddress("instance 1", now) }.linked()
                },
                isRight = {
                    assertSetUp(it)
                    assertEquals(it, setOf("instance 1"), google.works.keys)
                },
            )
        }

    @Test
    fun `as a sample finds the address gone`() =
        runTest {
            eachDeath(
                before = {
                    setUp()
                    host.tried = {
                        if (host.registered != null) host.findsItDead()
                        PushTried.Gone
                    }
                },
                happens = { it.linked().tries() },
            )
        }

    @Test
    fun `as the host is forgotten`() =
        runTest {
            eachDeath(
                happens = {
                    // Its one write, which is not this app's to be killed in.
                    disk.now.value = kept.forgotten()
                    host.registered = null
                    it.does { tidies() }
                },
                isRight = { assertNothingLeft(it) },
            )
        }

    private companion object {
        /** Fewer would say that nothing was tried. */
        const val FEWEST_STEPS = 2

        const val MOST_STEPS = 200
    }
}
