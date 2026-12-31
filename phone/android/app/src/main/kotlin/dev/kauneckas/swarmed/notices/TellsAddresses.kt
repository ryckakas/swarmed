package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/**
 * The one call that the app makes to a host while nobody has it open. Only [AddressJob] may use it, and
 * says why.
 */
internal fun interface CallsAtRest {
    /**
     * Reaches the [host], tells it where its notices go, and lets go of it.
     *
     * It is over within 20 seconds, and at once when the user opens the app or [stop] is completed. **Also
     * then it says what came of it,** instead of being cancelled: [AskFailed.NotSent] as long as not all of
     * it had gone out, and [AskFailed.NoAnswer] from then on. Only the call knows which of the two it is,
     * and after the first the host may be told again.
     */
    suspend fun tells(
        host: HostId,
        to: PushRegistration,
        stop: Job,
    ): PushDone
}

/**
 * Tells each host that is [owed] an address where its notices go by now. The push service may give out
 * another one while the app is closed, and until the host knows it the notices go nowhere.
 *
 * It is no second [Registering]: it asks a host nothing, gets no address and gives none up. All that it
 * cannot settle by the one call stays for the next link.
 *
 * As there, **that the host may have the address is on the disk before it is told** ([Place]), so the app
 * may be killed at any moment. If the disk does not take that, the host is not told.
 */
internal class TellsAddresses(
    private val kept: NoticesOfHosts,
    private val calls: CallsAtRest,
    /** That of the app. */
    private val version: String,
    /** The kinds that the user turned off on this phone. */
    private val off: () -> Set<WaitingKind>,
) {
    /**
     * Tells each of them once, one beside the other, so that none waits for one that does not answer. It
     * says whether another go may do what this one could not.
     *
     * It is not to be cancelled, but ends at most [A_MOMENT] after [stop] is completed. What came of the
     * calls is on the disk by then.
     */
    suspend fun all(stop: Job): Boolean {
        val off = off()
        return coroutineScope {
            kept
                .all()
                .map { (host, disk) -> async { tells(host, disk, off, stop) } }
                .awaitAll()
                .any { it }
        }
    }

    private suspend fun tells(
        host: HostId,
        disk: NoticesDisk,
        off: Set<WaitingKind>,
        stop: Job,
    ): Boolean {
        var owed: Place? = null
        val isKept =
            disk.change { kept ->
                owed = kept.owed()
                owed?.let { kept.with(place = it.beingTold()) } ?: kept
            }
        val before = owed
        val registration = before?.registration(off)
        return when {
            registration == null -> {
                false
            }

            !isKept -> {
                true
            }

            else -> {
                val came = cameOf(host, registration, stop)
                disk.notesAnswer(came, before, off, version) && came.mayGoLater()
            }
        }
    }

    /** What the call says. If it does not say it soon after [stop] either, nobody can tell. */
    private suspend fun cameOf(
        host: HostId,
        to: PushRegistration,
        stop: Job,
    ): PushDone =
        coroutineScope {
            val call = async { calls.tells(host, to, stop) }
            val came =
                select {
                    call.onAwait { it }
                    stop.onJoin { withTimeoutOrNull(A_MOMENT) { call.await() } }
                }
            call.cancel()
            came ?: PushFailed.Asked(AskFailed.NoAnswer)
        }

    private companion object {
        val A_MOMENT = 1.seconds
    }
}

/**
 * The place whose address the host is still to be told, or null if there is none.
 *
 * One that the host [perhaps][HostHas.Perhaps] has is not among them. It may be dead by now, and that only
 * the host can say, over a link. Nor is one that it refused, which it would do again.
 */
internal fun KeptNotices.owed(): Place? =
    place?.takeIf { isOn && !isGone && !it.isSpent && it.refused == null }?.takeIf {
        it.address != null && it.hostHas == HostHas.No
    }

/** The host has too much to do just now. */
private const val NOT_NOW = 503

/**
 * Whether the host was certainly not told, and may be the next time. After any other answer it would say
 * the same again, or has to be asked first how notices stand.
 */
private fun PushDone.mayGoLater(): Boolean =
    status() == NOT_NOW || (this as? PushFailed.Asked)?.why == AskFailed.NotSent
