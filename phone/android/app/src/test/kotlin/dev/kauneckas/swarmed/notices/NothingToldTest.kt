package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** That no address, key, secret or name is in the text of anything here, which a log could have. */
class NothingToldTest {
    private val hidden = listOf("hidden address", "hidden key", "hidden secret", "hidden signer")
    private val names =
        listOf("hidden instance", "hidden title", "hidden repository", "hidden task")

    @Test
    fun `nothing of what is kept or shown is in its text`() {
        val instance = Instance(names[0], hidden[3])
        val address = PushAddress(hidden[0], hidden[1], hidden[2])
        val place = Place(instance, address)
        val kept = KeptNotices(isOn = true, place = place, left = listOf(instance))
        val stands = PushStood.Stands(on = true, key = hidden[3], registered = true)
        val waiting =
            Waiting(
                Wait(1, WaitingKind.Failed, 2),
                names[1],
                names[2],
                names[3],
                quiet = false,
            )
        val shows =
            LastTold.Nothing.after(
                Pushed.Waits(1, listOf(waiting), more = 0),
                start = 1,
                null,
                emptySet(),
            )
        val settled = kept.without(instance)
        val steps =
            listOf(
                kept.next(stands, emptySet()) { names[0] },
                settled.next(stands, emptySet()) { names[0] },
                settled.turned(false).without(instance).next(stands, emptySet()) { names[0] },
                KeptNotices(isOn = true).next(stands, emptySet()) { names[0] },
            )
        val all =
            steps + steps.map { it.first } +
                listOf(instance, address, AddressGot.Got(address), place, kept, shows, shows.told) +
                listOf(shows.posts, shows.posts.single(), place.registration(emptySet())) +
                listOf(NoticeWords.of(waiting, "hidden host"), Refused(emptySet(), "1")) +
                listOf(KeptNotices(told = shows.told), PushFailed.TooOld)
        assertTrue("each kind of step", steps.map { it::class }.toSet().size == steps.size)
        val texts = all.map { "$it" }
        assertEquals(emptyList<String>(), texts.filter { "hidden" in it })
    }
}
