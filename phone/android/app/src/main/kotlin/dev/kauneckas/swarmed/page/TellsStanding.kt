package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/** Tells one page how the link to its host stands, and each time that this changed for the page. */
internal class TellsStanding(
    private val host: StateFlow<Shown.OnHost>,
    private val post: (String) -> Unit,
) {
    private val told = MutableStateFlow<String?>(null)

    /** Tells how it stands now before anything can wait. It goes on until it is cancelled. */
    suspend fun tells() {
        tell(host.value.link.value)
        host.collectLatest { it.link.collect(::tell) }
    }

    /**
     * Returns once the page was told that the link is gone, for whoever has heard of that in another
     * way. The page takes any answer as a sign that the host is there, also one that the app makes
     * up because it is not: so it has to hear of the link first.
     *
     * It does not wait for long, since a link that is quickly made again may stand as it did.
     */
    suspend fun untilGone() {
        withTimeoutOrNull(SOON) { told.first { it != AppSays.UP } }
    }

    private fun tell(stands: Standing?) {
        val now = said(stands)
        if (now == told.value) return
        post(now)
        told.value = now
    }

    private companion object {
        val SOON = 1.seconds
    }
}

/** How the page is told that the link [stands] so. Which way it goes is nothing to the page. */
private fun said(stands: Standing?): String =
    when (stands) {
        is Standing.Up -> AppSays.UP
        is Standing.Reaching -> if (stands.why.isSilence()) AppSays.SILENT else AppSays.DOWN
        is Standing.Over, is Standing.Stopped, is Broke, null -> AppSays.DOWN
    }

/** Whether the host was tried and does not answer. A phone without a network has tried nothing. */
private fun ReachFailed?.isSilence(): Boolean =
    this is ReachFailed.NotReached && (how == Unreached.NoAnswer || how == Unreached.Silent)
