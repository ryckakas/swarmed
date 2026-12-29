package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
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
    private val phones: Phones,
    private val scope: CoroutineScope,
    /** When there is to be a link, and when it is to be looked at. */
    private val wanted: StateFlow<Wanted>,
    private val hears: HearsOfHost,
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
     * a link its phone has nothing to do and rests.
     *
     * A host that [isTried] is being paired with just now. Its phone does one thing at a time, so it
     * is left alone, and the host has no link before it is shown again after that.
     */
    suspend fun show(
        entry: Entry?,
        isTried: Boolean,
    ) {
        link?.end()
        link = null
        shows.value =
            when (entry?.stands) {
                null, EntryStands.Asked -> Shown.Nobody
                EntryStands.Paired -> if (isTried) without(entry, null) else paired(entry)
                EntryStands.Unpaired -> without(entry, Standing.Over(ReachFailed.NotPaired))
            }
        // After it is shown, since this may wait a moment for the host to hear of it.
        if (entry != null && link == null && !isTried) phones.rest(entry.id, entry)
    }

    /** Shows the host that is shown as [host] says from now on, and leaves its link alone. */
    fun describe(host: KnownHost) {
        if (host.id != id) return
        shows.value =
            when (val now = shows.value) {
                is Shown.OnHost -> Shown.OnHost(host, now.link, now.asks, now.answered)
                else -> Shown.KeyUnreadable(host)
            }
    }

    /**
     * Has the link that is kept be tried now, and says whether there is one. One that rests stays so:
     * without a network there is nothing to try.
     */
    fun triesNow(): Boolean {
        val kept = link?.takeIf { it.goesOn } ?: return false
        if (wanted.value.isUp) kept.tryNow()
        return true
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
        when (val host = phones.rust.host(entry.id.bytes(), entry.relays)) {
            is HostRead.Found -> {
                val standing = MutableStateFlow<Standing?>(null)
                val kept = phone.keep(host.host)
                val now = Link(entry, kept, standing)
                link = now
                val keeps = hears.keepsRelays(entry.id)
                // No part of the link, whose end would lose what the host named right before it. It
                // ends by itself after that.
                scope.launch { hear(kept, keeps) }
                Shown.OnHost(entry.known(), standing, OverLink(kept), now.answered)
            }

            // It was a host once, by the rules of another version. Pairing again finds it.
            is HostRead.BadId, is HostRead.BadRelay, is HostRead.NoRelay -> {
                without(entry, Standing.Over(ReachFailed.NotReached(Unreached.NoAnswer)))
            }

            is Broke -> {
                without(entry, host)
            }
        }

    /** Shows the host without a link, and why there is none, or null if that is not known yet. */
    private fun without(
        entry: Entry,
        why: Standing?,
    ): Shown =
        Shown.OnHost(
            host = entry.known(),
            link = MutableStateFlow(why),
            answered = MutableStateFlow(entry.reachedAt),
        )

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

    private inner class Link(
        entry: Entry,
        private val kept: Kept,
        private val standing: MutableStateFlow<Standing?>,
    ) {
        private val id = entry.id
        private val last = MutableStateFlow(entry.reachedAt)
        private val from = wanted.value
        private val jobs: List<Job>

        /** When the host was last heard over it, or over one before it. */
        val answered: StateFlow<Long?> = last.asStateFlow()

        init {
            // Before it gets far. One that is kept while it is wanted tries by itself.
            if (!from.isUp) kept.rest()
            jobs = listOf(scope.launch { follow() }, scope.launch { goesByWanted() })
        }

        /** Whether it is kept up still. After any other standing only another link helps. */
        val goesOn: Boolean
            get() =
                when (standing.value) {
                    null, is Standing.Reaching, is Standing.Up -> true
                    is Standing.Over, is Standing.Stopped, is Broke -> false
                }

        private suspend fun follow() =
            kept.standing.collect { now ->
                val before = standing.value
                standing.value = now
                // A link that was quickly made anew may be up all along, and to a newer Swarmed.
                val said = now.said()?.takeIf { it != before?.said() }
                if (now == Standing.Over(ReachFailed.NotPaired)) {
                    hears.notPaired(standing)
                } else if (before is Standing.Up != now is Standing.Up) {
                    // As it comes and as it goes. In between the user sees that it is up.
                    last.value = hears.answered(id, said)
                } else if (said != null) {
                    last.value = hears.said(id, said)
                }
            }

        private suspend fun goesByWanted() {
            var before = from
            wanted.collect { now ->
                if (before.isUp && !now.isUp) kept.rest()
                if (now.isUp && now.times != before.times) kept.tryNow()
                before = now
            }
        }

        fun tryNow() = kept.tryNow()

        fun end() {
            jobs.forEach(Job::cancel)
            kept.end()
            // Later, since whoever ends it is at the host's file just now.
            val up = standing.value as? Standing.Up ?: return
            scope.launch { hears.answered(id, up.said()) }
        }
    }
}

/** What is done about what a host says over the link that is kept to it. */
internal interface HearsOfHost {
    /** The host said over this [link] that the phone is not paired any more. */
    suspend fun notPaired(link: StateFlow<Standing?>)

    /**
     * The link to this host is up, or was until now. Gives the time that is kept for that, together with
     * what the host [said] of its version, if it did just then.
     */
    suspend fun answered(
        id: HostId,
        said: HostSaid?,
    ): Long

    /** The same where this host [said] that and no link came up or went by it. */
    suspend fun said(
        id: HostId,
        said: HostSaid,
    ): Long

    /** Asked as a link to this host begins: what keeps the relays that the host names over it. */
    fun keepsRelays(id: HostId): suspend (List<String>) -> Unit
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
