package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.Pushes
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * How one host comes to send this phone notices: when something is done for that. What is done is in
 * [KeptNotices] and [next], and [DoesSteps] does it. There is one of these for each host, and it knows of
 * no other.
 *
 * - **One run at a time.** Whatever changes the matter ends the one that is under way, waits until it is
 *   over, and begins anew with what is kept by then. So nothing goes on for what the user has undone.
 * - **What is lost with a link is done over the next one.** Nothing here tries again by itself.
 */
internal class Registering(
    private val does: DoesSteps,
    private val disk: NoticesDisk,
    /** Lives as long as the app. */
    private val scope: CoroutineScope,
    lets: AndroidLets,
) {
    private val one = Mutex()
    private var link: Link? = null
    private var run: Job? = null
    private val lets = MutableStateFlow(lets)
    private val doing = MutableStateFlow(Doing())

    val stands: Flow<NoticesStand> =
        combine(disk.now, doing, this.lets, KeptNotices::stand).distinctUntilChanged()

    /** What [stands] begins with. */
    val standsNow: NoticesStand get() = disk.now.value.stand(doing.value, lets.value)

    /**
     * Has the push service forget what it still has to. For the start of the app, and for a host that was
     * just forgotten, of which nothing else is left to do.
     */
    suspend fun tidies() = begins()

    /** A link to the host came up, or null as it is gone. */
    suspend fun linked(host: Pushes?) {
        // An address that is under way is kept without a link too, and told by [AddressJob] or over the
        // next one.
        if (host == null) alone { link = null } else begins { link = Link(host) }
    }

    /** What Android lets the app show from now on. */
    suspend fun lets(now: AndroidLets) {
        if (now.off == lets.value.off) lets.value = now else begins { lets.value = now }
    }

    /** The user turned the switch. It says whether that is kept: if not, all is as it was. */
    suspend fun turns(isOn: Boolean): Boolean {
        begins {
            if (disk.change { it.turned(isOn) }) doing.value = Doing()
        }
        return disk.now.value.isOn == isOn
    }

    /** Has the host send a sample, as the user asked for, and says what came of it. */
    suspend fun tries(): SampleCame {
        val host = alone { link?.host }
        val place = disk.now.value.place
        if (host == null || place == null) return SampleCame.NotAsked
        val tried = host.pushTry()
        return tried.came() ?: anew(gone = place.takeIf { tried is PushTried.Gone })
    }

    /**
     * Asks the host again how notices stand, and says what the user can do after that. Nothing comes through
     * to where the one that is [gone] was, if any is.
     */
    private suspend fun anew(gone: Place?): SampleCame {
        begins { if (gone != null) disk.notesGone(gone) }
        isDone()
        val isOn = standsNow is NoticesStand.On
        return if (isOn) SampleCame.SetUpAnew else SampleCame.SeeSwitch
    }

    /** Waits until nothing is under way any more, also of what began meanwhile. */
    private suspend fun isDone() {
        var last: Job? = null
        while (true) {
            val now = alone { run }
            if (now === last) return
            now?.join()
            last = now
        }
    }

    /** Ends what is under way, and begins anew after [change]. */
    private suspend fun begins(change: suspend () -> Unit = {}) =
        alone {
            run?.cancelAndJoin()
            change()
            val link = link
            doing.value = doing.value.copy(isBusy = link != null)
            run =
                scope.launch {
                    val found = does.all(link, { lets.value.off }, ::hostAnswered)
                    doing.value = Doing(found = found)
                }
        }

    /** What was in the way before is not known to be any more. */
    private fun hostAnswered() {
        doing.value = doing.value.copy(found = null)
    }

    /** Not broken off halfway when who asked for it goes, or nothing would begin anew. */
    private suspend fun <T> alone(what: suspend () -> T): T =
        withContext(scope.coroutineContext + NonCancellable) { one.withLock { what() } }
}

/** One link to a host, from when it came up. */
internal class Link(
    val host: Pushes,
) {
    /** How often the host was asked over it once more how notices stand, since it contradicted itself. */
    var timesAgain = 0
}
