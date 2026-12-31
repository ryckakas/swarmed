package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.WaitingKind
import org.junit.Assert.assertEquals
import org.junit.Test

/** What the screen has to say of the notices of a host: the rule by itself. */
class NoticesStandTest {
    private val address = PushAddress("address", "key", "secret")
    private val got = Place(Instance("instance", A_KEY), address)
    private val off = KeptNotices()
    private val on = KeptNotices(isOn = true, place = got.taken(emptySet()))
    private val busy = Doing(isBusy = true)
    private val finished = setOf(WaitingKind.Finished)

    private fun KeptNotices.says(
        doing: Doing = Doing(),
        lets: AndroidLets = ALL_KINDS_ON,
    ) = stand(doing, lets)

    @Test
    fun `while they are off nothing else is said`() {
        val found = Doing(isBusy = true, found = NoticesStand.HostTooOld)
        assertEquals(NoticesStand.Off, off.says(found, AndroidLets(false, finished)))
    }

    @Test
    fun `that Android lets the app show none comes before all that is found out later`() {
        val none = AndroidLets(showAny = false, off = emptySet())
        for (doing in listOf(Doing(), busy, Doing(found = NoticesStand.GoogleNotReached))) {
            assertEquals(NoticesStand.NoPermission, on.says(doing, none))
        }
    }

    @Test
    fun `they are on once the host said so, and stay on while it is asked or told more`() {
        val being = NoticesStand.BeingSetUp
        val asked = KeptNotices(isOn = true, place = got.beingTold())
        assertEquals(listOf(being, being), listOf(KeptNotices(true), asked).map { it.says(busy) })
        assertEquals(NoticesStand.On(emptySet()), on.says(busy))
        val told = KeptNotices(isOn = true, place = got.taken(emptySet()).beingTold())
        val lets = AndroidLets(showAny = true, off = finished)
        assertEquals(NoticesStand.On(finished), told.says(busy, lets))
    }

    @Test
    fun `what is not set up and not under way waits for the host`() {
        val spent = KeptNotices(isOn = true, place = got.taken(emptySet()).spent())
        for (kept in listOf(KeptNotices(isOn = true), spent)) {
            assertEquals(NoticesStand.NotConnected, kept.says())
            assertEquals(NoticesStand.BeingSetUp, kept.says(busy))
        }
    }

    @Test
    fun `never on for what is known to be in the way`() {
        val offThere = on.with(isOffThere = true)
        assertEquals(NoticesStand.OffOnHost, offThere.says(busy))
        val refused = on.with(place = got.asBefore(got, Refused(finished, "1")))
        val lets = AndroidLets(showAny = true, off = finished)
        assertEquals(NoticesStand.AppNotUnderstood, refused.says(lets = lets))
        val found = NoticesStand.HostAtFault
        assertEquals(found, on.says(Doing(found = found)))
    }
}
