package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.notices.CallsAtRest
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * The one call to a host while nobody has the app before them ([CallsAtRest]).
 *
 * - **It ends as the user comes,** whichever host it is to, and also if the app knows of no network. The
 *   app's own link tells the host then what there is to tell, and the phone of the host may be needed for
 *   that.
 * - **"Not paired" forgets nothing here.** The link that is kept hears it too, and so does the app by the
 *   host's last push.
 */
internal class AtRest(
    private val wanted: StateFlow<Wanted>,
    /**
     * Has a caller take what there is to call the host over, or says why it is not called. It is taken
     * before this returns: what it gives would be lost if the caller has gone by then.
     */
    private val lends: suspend (HostId, takes: (LinkAtRest) -> Unit) -> AskFailed?,
) : CallsAtRest {
    override suspend fun tells(
        host: HostId,
        to: PushRegistration,
        stop: Job,
    ): PushDone {
        var over: LinkAtRest? = null
        return try {
            val why = lends(host) { over = it }
            over?.link?.tells(to, stop) ?: PushFailed.Asked(why ?: AskFailed.NotSent)
        } finally {
            over?.isDone?.invoke()
        }
    }

    private suspend fun Kept.tells(
        to: PushRegistration,
        stop: Job,
    ): PushDone =
        coroutineScope {
            val told = pushRegisterAtRest(to)
            val ends =
                listOf(
                    launch { stop.join().also { told.end() } },
                    launch { wanted.first { it.isOpen }.also { told.end() } },
                )
            try {
                told.answered()
            } finally {
                // It goes on by itself, also once nobody waits for it.
                told.end()
                ends.forEach(Job::cancel)
            }
        }
}

/** A link that rests, for one call over it. */
internal class LinkAtRest(
    val link: Kept,
    /** Gives it back. If something else has the host's phone by now, that keeps it. */
    val isDone: () -> Unit = {},
)
