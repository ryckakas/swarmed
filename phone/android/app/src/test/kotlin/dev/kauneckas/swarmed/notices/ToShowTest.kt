package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

/** From the last list to the new one: what is posted, what stays and what goes. */
class ToShowTest {
    private val roses = Wait(session = 12, WaitingKind.NeedsYou, since = 100)
    private val hedge = Wait(session = 15, WaitingKind.Failed, since = 90)
    private val fence = Wait(session = 9, WaitingKind.Finished, since = 80)

    private fun waiting(
        wait: Wait,
        quiet: Boolean = false,
    ) = Waiting(wait, "a title", "a repository", "a task", quiet)

    private fun list(
        number: Long,
        vararg waits: Wait,
    ) = Pushed.Waits(number, waits.map { waiting(it) }, more = 0)

    private fun LastTold.after(
        list: Pushed.Waits,
        onPage: Set<Long>? = null,
        start: Long = THIS_START,
        there: Set<Long> = emptySet(),
    ) = after(list, start, onPage, there)

    private fun LastTold.heldTo(onPage: Set<Long>) = heldTo(onPage, there = emptySet())

    /** What was told once these waited. */
    private fun told(vararg waits: Wait) = LastTold(number = 1, THIS_START, waits.toSet())

    private fun ToShow.assertIs(
        loud: List<Wait> = emptyList(),
        silent: List<Wait> = emptyList(),
        leaves: Set<Long> = emptySet(),
        takesAway: Set<Long> = emptySet(),
    ) {
        assertEquals("with sound", loud, posts.filter { it.hasSound }.map { it.waiting.wait })
        assertEquals("without", silent, posts.filter { !it.hasSound }.map { it.waiting.wait })
        assertEquals("stay", leaves, this.leaves)
        assertEquals("go", takesAway, this.takesAway)
    }

    @Test
    fun `the first list is posted whole and in its order`() {
        val first = LastTold.Nothing.after(list(1, roses, hedge, fence))
        first.assertIs(loud = listOf(roses, hedge, fence))
        assertEquals(LastTold(1, THIS_START, setOf(roses, hedge, fence)), first.told)
    }

    @Test
    fun `a list takes the place of the one before, and what is in both is not posted again`() {
        val next = told(roses, hedge).after(list(2, roses, fence))
        next.assertIs(loud = listOf(fence), leaves = setOf(12), takesAway = setOf(15))
        assertEquals(setOf(roses, fence), next.told.waits)
    }

    @Test
    fun `an empty list takes all away`() {
        val next = told(roses, hedge).after(list(2))
        next.assertIs(takesAway = setOf(12, 15))
        assertEquals(LastTold(2, THIS_START, emptySet()), next.told)
    }

    @Test
    fun `a list whose number is not higher came late and changes nothing`() {
        val last = LastTold(number = 5, THIS_START, setOf(roses))
        for (number in listOf(5L, 4L, 0L, -1L, Long.MIN_VALUE)) {
            val next = last.after(list(number, hedge))
            next.assertIs(leaves = setOf(12))
            assertSame(last, next.told)
        }
        val afterRestart = last.after(list(5, hedge), start = THIS_START + 1)
        assertSame(last, afterRestart.told)
    }

    @Test
    fun `a session that waits in another way, or since another time, has a new notice`() {
        val done = roses.copy(kind = WaitingKind.Finished)
        val again = roses.copy(since = 200)
        for (other in listOf(done, again)) {
            told(roses).after(list(2, other)).assertIs(loud = listOf(other))
        }
    }

    @Test
    fun `what the user has seen in the app comes without a sound`() {
        val list = Pushed.Waits(2, listOf(waiting(roses, quiet = true), waiting(hedge)), more = 0)
        LastTold.Nothing.after(list).assertIs(loud = listOf(hedge), silent = listOf(roses))
        told(roses).after(list).assertIs(loud = listOf(hedge), leaves = setOf(12))
    }

    @Test
    fun `after a restart of the phone all is posted, and what was told before without a sound`() {
        val next = told(roses, fence).after(list(2, roses, hedge), start = THIS_START + 1)
        next.assertIs(loud = listOf(hedge), silent = listOf(roses), takesAway = setOf(9))
        assertEquals(THIS_START + 1, next.told.start)
        val later = next.told.after(list(3, roses, hedge), start = THIS_START + 1)
        later.assertIs(leaves = setOf(12, 15))
    }

    @Test
    fun `the page's list takes away and never adds, and what it took away does not come again`() {
        val last = told(roses, hedge)
        val held = last.heldTo(setOf(15, 99))
        held.assertIs(leaves = setOf(15), takesAway = setOf(12))
        assertSame(last, held.told)
        held.told.heldTo(setOf(12, 15)).assertIs(leaves = setOf(12, 15))
        held.told.after(list(2, roses, hedge)).assertIs(leaves = setOf(12, 15))
    }

    @Test
    fun `where only what is on the screen still counts, the next list has all others anew`() {
        val rest = told(roses, hedge).onlyOf(setOf(12, 99))
        assertEquals(told(roses), rest)
        val next = rest.after(list(2, roses, hedge), there = setOf(12))
        next.assertIs(loud = listOf(hedge), leaves = setOf(12))
        assertSame("a late one is late", rest, rest.after(list(1, hedge)).told)
    }

    @Test
    fun `a push that comes late is held to the page's list`() {
        val next = told(roses, hedge).after(list(2, roses, hedge, fence), onPage = setOf(15))
        next.assertIs(leaves = setOf(15), takesAway = setOf(12))
        assertEquals("the fence was never told", setOf(roses, hedge), next.told.waits)

        val later = next.told.after(list(3, roses, hedge, fence))
        later.assertIs(loud = listOf(fence), leaves = setOf(12, 15))
    }

    @Test
    fun `with the page's list in any order, what was answered there does not come back`() {
        val onPage = setOf(15L)
        val pageFirst = LastTold.Nothing.after(list(1, roses, hedge), onPage)
        pageFirst.assertIs(loud = listOf(hedge))
        LastTold.Nothing
            .after(list(1, roses, hedge))
            .told
            .heldTo(onPage)
            .assertIs(leaves = setOf(15), takesAway = setOf(12))
    }

    /** As when the disk took nothing after it was posted. */
    @Test
    fun `what is on the screen and was never told goes with the rest`() {
        val there = setOf(12L, 15L)
        val next = LastTold.Nothing.after(list(1, hedge), there = there)
        next.assertIs(loud = listOf(hedge), takesAway = setOf(12))
        val held = LastTold.Nothing.heldTo(setOf(15), there)
        held.assertIs(leaves = setOf(15), takesAway = setOf(12))
        val late = told(roses).after(list(1, roses), there = there)
        late.assertIs(leaves = setOf(12))
    }

    @Test
    fun `a session that is in a list twice has the first of the two`() {
        val twice = roses.copy(kind = WaitingKind.Finished)
        val next = LastTold.Nothing.after(list(1, roses, twice))
        next.assertIs(loud = listOf(roses))
        assertEquals(setOf(roses), next.told.waits)
        next.told.after(list(2, roses, twice)).assertIs(leaves = setOf(12))
    }

    @Test
    fun `the lists of two hosts have nothing to do with each other`() {
        val studio = told(roses)
        val mac = LastTold.Nothing.after(list(1, roses, hedge))
        mac.assertIs(loud = listOf(roses, hedge))
        assertEquals("a number counts for its own host", 1L, mac.told.number)
        studio.after(list(2)).assertIs(takesAway = setOf(12))
        assertEquals(setOf(roses, hedge), mac.told.waits)
    }

    private companion object {
        const val THIS_START = 7L
    }
}
