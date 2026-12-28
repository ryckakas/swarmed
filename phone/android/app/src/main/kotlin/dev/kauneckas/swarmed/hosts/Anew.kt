package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * Has another link kept in the place of one that has ended and that nobody tries any more, where that
 * may help without the user:
 *
 * - **After a mistake in the app,** which may not come again. Each pause is twice as long as the last,
 *   until a link was up for a while, so that a mistake that comes each time costs little.
 * - **After versions that did not fit,** once each time that the user comes back: they may have
 *   updated the host meanwhile. The app itself starts anew with an update of its own.
 *
 * All of it only while a link is [Wanted].
 */
internal class Anew(
    private val shown: StateFlow<Shown>,
    private val wanted: StateFlow<Wanted>,
    /** Keeps another link, unless it is not this one any more that is shown. */
    private val keeps: suspend (StateFlow<Standing?>) -> Unit,
) {
    private var pause = FIRST_PAUSE

    suspend fun run() =
        shown.map { (it as? Shown.OnHost)?.link }.distinctUntilChanged().collectLatest { link ->
            link?.collectLatest { standing ->
                if (waits(standing)) keeps(link)
            }
        }

    /** Waits until another link may help, or says that none does. */
    private suspend fun waits(standing: Standing?): Boolean =
        when (standing) {
            is Broke -> {
                delay(pause)
                pause = minOf(pause * 2, LONGEST_PAUSE)
                wanted.first { it.isUp }
                true
            }

            is Standing.Over -> {
                val visits = wanted.value.visits
                val helps = standing.why is ReachFailed.VersionsDoNotFit
                if (helps) wanted.first { it.isUp && it.visits != visits }
                helps
            }

            is Standing.Up -> {
                delay(LONGEST_PAUSE)
                pause = FIRST_PAUSE
                false
            }

            null, is Standing.Reaching, is Standing.Stopped -> {
                false
            }
        }

    private companion object {
        val FIRST_PAUSE = 5.seconds
        val LONGEST_PAUSE = 5.minutes
    }
}
