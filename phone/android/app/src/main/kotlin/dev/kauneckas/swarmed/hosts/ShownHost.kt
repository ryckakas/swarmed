package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch

/**
 * The host that the app shows and the link to it, which go together: there is never a second link.
 * But for [now] it is for one at a time.
 */
internal class ShownHost(
    private val rust: Rust,
    private val phones: Phones,
    private val scope: CoroutineScope,
    /** Called when the host says over this link that the phone is not paired any more. */
    private val notPaired: suspend (StateFlow<Standing?>) -> Unit,
    /** Asked as a link to this host begins: what keeps the relays that the host names over it. */
    private val keepsRelays: (HostId) -> suspend (List<String>) -> Unit,
) {
    private val shows = MutableStateFlow<Shown>(Shown.Loading)
    private var link: Link? = null

    val now: StateFlow<Shown> = shows.asStateFlow()

    /** The host that is shown, or null if none is. */
    val id: HostId?
        get() =
            when (val now = shows.value) {
                is Shown.Loading, is Shown.Nobody -> null
                is Shown.OnHost -> now.host.id
                is Shown.KeyUnreadable -> now.host.id
            }

    /**
     * Ends the link there is, and shows [entry] with one of its own if the phone is paired. Without
     * a link its phone has nothing to do and [rests], unless somebody else needs it.
     */
    suspend fun show(
        entry: Entry?,
        rests: Boolean = true,
    ) {
        link?.end()
        link = null
        shows.value =
            when (entry?.stands) {
                null, EntryStands.Asked -> Shown.Nobody
                EntryStands.Paired -> paired(entry)
                EntryStands.Unpaired -> without(entry, Standing.Over(ReachFailed.NotPaired))
            }
        // After it is shown, since this may wait a moment for the host to hear of it.
        if (entry != null && link == null && rests) phones.rest(entry.id, entry)
    }

    /** Shows the host that is shown as [host] says from now on, and leaves its link alone. */
    fun describe(host: KnownHost) {
        if (host.id != id) return
        shows.value =
            when (val now = shows.value) {
                is Shown.OnHost -> Shown.OnHost(host, now.link, now.asks)
                else -> Shown.KeyUnreadable(host)
            }
    }

    /** Whether the link to this host is up, or is being made. */
    fun isLinkedTo(id: HostId): Boolean = link != null && id == this.id

    /** Whether it still shows the host over this link. */
    fun shows(link: StateFlow<Standing?>): Boolean = (shows.value as? Shown.OnHost)?.link === link

    private suspend fun paired(entry: Entry): Shown =
        when (val found = phones.by(entry.id, entry.key)) {
            is PhoneFor.One -> {
                linked(entry, found.phone)
            }

            is PhoneFor.None -> {
                Shown.KeyUnreadable(entry.known())
            }

            is PhoneFor.Bug -> {
                without(entry, found.broke)
            }
        }

    private fun linked(
        entry: Entry,
        phone: Phone,
    ): Shown =
        when (val host = rust.host(entry.id.bytes(), entry.relays)) {
            is HostRead.Found -> {
                val standing = MutableStateFlow<Standing?>(null)
                val kept = phone.keep(host.host)
                link = Link(kept, scope.launch { follow(kept, standing) })
                val keeps = keepsRelays(entry.id)
                // No part of the link, whose end would lose what the host named right before it. It
                // ends by itself after that.
                scope.launch { hear(kept, keeps) }
                Shown.OnHost(entry.known(), standing, OverLink(kept))
            }

            // It was a host once, by the rules of another version. Pairing again finds it.
            is HostRead.BadId, is HostRead.BadRelay, is HostRead.NoRelay -> {
                without(entry, Standing.Over(ReachFailed.NotReached(Unreached.NoAnswer)))
            }

            is Broke -> {
                without(entry, host)
            }
        }

    /** Shows the host without a link, and why there is none. */
    private fun without(
        entry: Entry,
        why: Standing,
    ): Shown = Shown.OnHost(entry.known(), MutableStateFlow(why))

    private suspend fun follow(
        kept: Kept,
        standing: MutableStateFlow<Standing?>,
    ) {
        kept.standing.collect { now ->
            standing.value = now
            if (now == Standing.Over(ReachFailed.NotPaired)) notPaired(standing)
        }
    }

    private suspend fun hear(
        kept: Kept,
        keeps: suspend (List<String>) -> Unit,
    ) {
        kept.relays.collect { told ->
            when (told) {
                is RelaysTold.Changed -> keeps(told.host.relays)

                // How the link stands says so too.
                is Broke -> Unit
            }
        }
    }

    private class Link(
        private val kept: Kept,
        private val follows: Job,
    ) {
        fun end() {
            follows.cancel()
            kept.end()
        }
    }
}

/**
 * What a page may ask of its host. It is less than [Kept] has: to look at the link, to end it and to
 * keep where the host is found are the app's own.
 */
interface MayAsk {
    /** As [Kept.ask]. */
    suspend fun ask(request: Request): Asked

    /** As [Kept.events]. */
    val events: Flow<Heard>

    /** As [Kept.cameOf]. */
    suspend fun cameOf(press: Press): CameOf
}

private class OverLink(
    private val kept: Kept,
) : MayAsk {
    override suspend fun ask(request: Request): Asked = kept.ask(request)

    override val events: Flow<Heard> get() = kept.events

    override suspend fun cameOf(press: Press): CameOf = kept.cameOf(press)
}

/** For a host that no link is kept to. */
internal data object NoLink : MayAsk {
    override suspend fun ask(request: Request): Asked = AskFailed.NotSent

    override val events: Flow<Heard> = flowOf(AskFailed.NotSent)

    override suspend fun cameOf(press: Press): CameOf = CameOf.NotSent
}
