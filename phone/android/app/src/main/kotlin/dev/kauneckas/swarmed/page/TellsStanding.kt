package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/** Tells one page how the link to its host stands, and each time that this changed for the page. */
internal class TellsStanding(
    private val host: StateFlow<Shown.OnHost>,
    private val network: StateFlow<Network>,
    private val post: (String) -> Unit,
) {
    private val told = MutableStateFlow<String?>(null)

    /** Tells how it stands now before anything can wait. It goes on until it is cancelled. */
    @OptIn(ExperimentalCoroutinesApi::class)
    suspend fun tells() {
        tell(said(host.value.link.value, network.value))
        combine(host.flatMapLatest { it.link }, network, ::said).collect(::tell)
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

    private fun tell(now: String) {
        if (now == told.value) return
        post(now)
        told.value = now
    }

    private companion object {
        val SOON = 1.seconds
    }
}

/**
 * How the page is told that the link [stands] so, over this [network]. Which way it goes is nothing to
 * the page.
 *
 * Android knows that the phone is offline before any try has failed, and before the link that there was
 * is known to be gone. While a link is only being made there is nothing to say of why there is none.
 */
private fun said(
    stands: Standing?,
    network: Network,
): String =
    if (network == Network.None) {
        AppSays.OFFLINE
    } else {
        when (stands) {
            is Standing.Up -> AppSays.UP

            is Standing.Reaching -> said(stands.why)

            is Standing.Over, is Broke -> AppSays.STOPPED

            // Each lasts a moment: a pairing with the same host has the phone, or nothing is known yet.
            is Standing.Stopped, null -> AppSays.DOWN
        }
    }

private fun said(why: ReachFailed?): String =
    when ((why as? ReachFailed.NotReached)?.how) {
        Unreached.NoAnswer, Unreached.Silent -> AppSays.SILENT
        Unreached.NoRelay -> AppSays.NO_RELAY
        Unreached.RelayRefuses -> AppSays.APP_TOO_OLD
        Unreached.Phone, Unreached.Refused, null -> AppSays.DOWN
    }
