package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** Saves again and again what the disk did not take, until [saves] says that nothing of it is left. */
internal class Later(
    private val scope: CoroutineScope,
    private val saves: suspend () -> Boolean,
) {
    private var goesOn: Job? = null

    /** One that waits already begins anew: it may just have found that nothing was left to save. */
    fun begins() {
        goesOn?.cancel()
        goesOn =
            scope.launch {
                var pause = FIRST_PAUSE
                do {
                    delay(pause)
                    pause = minOf(pause * 2, LONGEST_PAUSE)
                } while (!saves())
            }
    }

    private companion object {
        /** Until the first try. Each pause after it is twice as long. */
        val FIRST_PAUSE = 1.seconds
        val LONGEST_PAUSE = 1.minutes
    }
}
