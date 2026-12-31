package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting

/**
 * What the user was told last of what waits on one host. No name is in it.
 *
 * A host has one notice for each session, so one that waits in another way takes the place of the one
 * before.
 */
data class LastTold(
    /** That of the newest push, or null before the first. */
    val number: Long?,
    /** Which start of the phone that was in, by any number that is another after each. */
    val start: Long,
    /** Each of which there was a notice, whatever became of that, but for what [onlyOf] leaves out. */
    val waits: Set<Wait>,
) {
    companion object {
        val Nothing = LastTold(number = null, start = 0, waits = emptySet())
    }
}

/**
 * What becomes of the notices of one host. [after], [heldTo] and [onlyOf] are the whole rule.
 *
 * - **The newest list takes the place of all before it.** One that comes late changes nothing.
 * - **The same wait is the same notice.** It is posted once, whether the user swiped it away since or
 *   opened its session.
 * - **After a restart of the phone nothing is on the screen any more.** So all of the next list is posted,
 *   and what was told before comes without a sound.
 * - **A page of the host that is connected knows better than a push that was under way.** So for as long
 *   as its list counts, nothing is posted that is not on it. It never has anything posted itself.
 * - **What the user could not see was not told.** So as they turn a kind on or off in Android's settings,
 *   only what is on the screen still counts. By that one that they swiped away may come back once.
 * - **Whatever waits no more goes, also what nobody knows to have told:** the disk may not have taken that.
 *   Nothing else would take it away, since a notice does not go as it is pressed.
 */
internal class ToShow(
    /** The most pressing first. */
    val posts: List<Post>,
    /** The sessions whose notices stay as they are, or stay away. */
    val leaves: Set<Long>,
    /** The sessions whose notices go. It is no error if one is gone already. */
    val takesAway: Set<Long>,
    /** What was told last from now on. */
    val told: LastTold,
) {
    override fun toString(): String =
        "ToShow(posts=${posts.size}, leaves=${leaves.size}, takesAway=${takesAway.size})"
}

/** A notice to be posted, in place of one that the session may have. */
internal class Post(
    val waiting: Waiting,
    val hasSound: Boolean,
) {
    override fun toString(): String = "Post($waiting, hasSound=$hasSound)"
}

/**
 * What a push with this [list] changes.
 *
 * What the page keeps back is not told by that: the page may not have heard of it yet. So it is posted if
 * a later push still has it.
 */
internal fun LastTold.after(
    list: Pushed.Waits,
    /** Which start of the phone this is. */
    start: Long,
    /** The sessions that wait by the page's list, or null while there is none that counts. */
    onPage: Set<Long>?,
    /** The sessions that have a notice on the screen. */
    there: Set<Long>,
): ToShow {
    if (number != null && list.number <= number) return unchanged()
    // A host has a session in it once. Of one that has not, the most pressing counts.
    val listed = list.waits.distinctBy { it.wait.session }
    val shown = listed.filter { onPage == null || it.wait.session in onPage }
    val (known, new) = shown.partition { it.wait in waits }
    val posted = if (start == this.start) new else shown
    return ToShow(
        posts = posted.map { Post(it, hasSound = !it.quiet && it.wait !in waits) },
        leaves = if (start == this.start) known.sessions() else emptySet(),
        takesAway = waits.sessions() + there - shown.sessions(),
        told = LastTold(list.number, start, toldOf(listed, shown)),
    )
}

/**
 * What the page's list changes, by which these sessions still wait and are not open before the user. Those
 * that are [there] have a notice on the screen.
 */
internal fun LastTold.heldTo(
    onPage: Set<Long>,
    there: Set<Long>,
): ToShow {
    val (stay, go) = (waits.sessions() + there).partition { it in onPage }
    return ToShow(posts = emptyList(), leaves = stay.toSet(), takesAway = go.toSet(), told = this)
}

/**
 * What still counts as told where only the notices of the sessions that are [there] do. The number stays:
 * a list that comes late is no newer by this.
 */
internal fun LastTold.onlyOf(there: Set<Long>): LastTold =
    copy(waits = waits.filter { it.session in there }.toSet())

private fun LastTold.unchanged(): ToShow =
    ToShow(posts = emptyList(), leaves = waits.sessions(), takesAway = emptySet(), told = this)

private fun LastTold.toldOf(
    listed: List<Waiting>,
    shown: List<Waiting>,
): Set<Wait> = listed.map { it.wait }.filter { it in waits }.toSet() + shown.map { it.wait }

@JvmName("sessionsOfWaits")
private fun Set<Wait>.sessions(): Set<Long> = map { it.session }.toSet()

private fun List<Waiting>.sessions(): Set<Long> = map { it.wait.session }.toSet()
