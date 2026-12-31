package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.notices.BeforeTheProof
import dev.kauneckas.swarmed.notices.CallsAtRest
import dev.kauneckas.swarmed.notices.NoticesOfHosts
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.util.UUID

/**
 * The hosts, kept on the phone's disk.
 *
 * - **A key is on the disk before a code is used.** So whatever becomes of the app while the host's
 *   user is asked, the next code of that host finds out whether they said yes.
 * - **No failed pairing loses a host.** Until a yes, a try leaves all that is kept of the host as it
 *   is, and has its key beside the old one if that cannot be read. The one exception is on Android 10
 *   and 11, where no other host has a key: if the one in the Keystore is not found, a try makes another
 *   at once, and the old one is gone by that if it was there after all.
 * - **Nor does it cost the others their keys.** One key in the Keystore encrypts those of all hosts. On
 *   Android 10 and 11 it may be there though it is not found, and to make another deletes it. So one is
 *   made there only where no other host can lose its own by it, or once the user said yes to that.
 * - **One link at a time,** to the host that is shown. A try with another host leaves it alone; one
 *   with the same host ends it, since a phone does one thing at a time, and it is kept again after.
 * - **A host that is not shown is left alone:** no link, no try and no lookup, but for the two calls
 *   below. As another is shown, the link of the one before is closed before anything else is done, so
 *   there and back at once never has the phone there twice with one key.
 * - **There is a link only while it is [Wanted]:** it rests else, and is tried at once when something
 *   changed that may help. One that ended is kept [Anew] where that may help by itself.
 * - **A host is looked for where it said last,** whether by a code or over a link. What it names over
 *   a link counts at once, and is on the disk as soon as that takes it, for the next start. The link
 *   itself goes by it already.
 * - **What a host says of its version is kept** as its link comes up, and where the two do not fit:
 *   [HostSaid]. It is of the last time, and goes with all else of a host that is gone.
 * - **"Not paired" has the phone forget the host,** over the link that is kept or as the host's last push,
 *   and nothing else does. One write takes the key, the relays and all but [KnownHost] from the disk
 *   ([Entry.forgotten]), so the app may be killed at any moment. The rest follows from it: the phone here
 *   goes at once, and what the host's page left goes as `HostPages` hears of it, or at the next start. If
 *   the disk does not take that write, nothing is forgotten yet, and it is tried again.
 * - **A host that the user removes is gone with one write too,** also the key of a try with it. Only
 *   then is it asked to take the phone off its list, once, by the phone that still has the key: it is
 *   gone from the app whatever comes of that. Its file has a note before the host is asked, which goes
 *   only once the host said so, the user has read it, or the phone is paired with it anew
 *   ([RemovedHosts]). Where a try left a key too, the host's word does not end it. So an app that is
 *   killed at any moment tells rather too much than too little.
 * - **While nobody has the app before them any host may be called once,** to tell it where its notices go
 *   ([CallsAtRest]). Nothing that the host says then changes anything here.
 * - **One thing at a time in here,** and none is broken off halfway when who asked for it goes. Only
 *   those two calls are made beside it, since they may take ten seconds and more.
 *
 * There may be only one of these in a process, since it has the one [Phone] for each host.
 */
class KeptHosts internal constructor(
    /** Where the files are: in the folder that Android leaves out of backups. */
    directory: File,
    private val phones: Phones,
    /** The time, in milliseconds since 1970. */
    private val clock: () -> Long,
    /** Lives as long as the app. It has to outlive a failure, and may read the disk. */
    private val scope: CoroutineScope,
    /** When there is to be a link at all, and when it is to be tried at once. */
    private val wanted: StateFlow<Wanted>,
    /** For where their pushes go. */
    forNotices: KeySafe,
) : Hosts {
    private val later = Later(scope) { alone { forgetting.savesTheRest() } }
    private val files = HostFiles(directory)
    private val entries = Entries(files, later::begins)
    private val there = KnownEntries(entries)
    private val screen: ShownHost =
        ShownHost(phones, scope, wanted, Hears())

    private val tries = Tries<Try>()

    private val forgetting = Forgetting()
    private val one = Mutex()

    override val profilesLeft: ProfilesLeft = Left()

    override val shown: StateFlow<Shown> = screen.now

    override val all: StateFlow<List<KnownHost>> = entries.forScreens.known

    override val notices: NoticesOfHosts = KeptOfHosts(forNotices, entries, ::alone)

    @BeforeTheProof
    override val atRest: CallsAtRest =
        AtRest(wanted) { host, takes -> alone { lends(host, takes) } }

    private val removing = Removing()

    override val removed: RemovedHosts = removing

    init {
        val anew =
            Anew(screen.now, wanted) { ended ->
                alone {
                    val id = screen.id
                    val isFree = id != null && id !in tries
                    if (isFree && screen.shows(ended)) shows(entries[id])
                }
            }
        scope.launch { anew.run() }
    }

    // The last of all, since it uses the others at once.
    private val started =
        scope.launch {
            one.withLock {
                entries.load(clock())
                // An app from before this one forgot them has kept them whole.
                forgetting.left +=
                    there
                        .all()
                        .filter { it.stands == EntryStands.Unpaired && !it.isForgotten }
                        .map { it.id }
                if (!forgetting.savesTheRest()) later.begins()
                shows(there.lastShown())
            }
        }

    override suspend fun namesInUse(): Set<String>? =
        alone {
            val unpaired = entries.all().filter { it.stands == EntryStands.Unpaired }
            files.names()?.minus(unpaired.map { it.id.hashed() }.toSet())
        }

    override suspend fun ready(
        code: Code,
        mayLoseOthers: Boolean,
    ): Ready =
        alone {
            val id = HostId(code.host.id)
            val entry = entries[id] ?: Entry.of(id)
            val keep = { sealed: ByteArray ->
                entries.save(entry.asked(sealed, code.host.relays, clock()))
            }
            val mayMakeKey = mayLoseOthers || !entries.othersMayHaveKey(id)
            when (val found = phones.toPair(id, entry, mayMakeKey, keep)) {
                is PhoneFor.One -> {
                    val next = Try(id, found, code.host.relays)
                    tries[id] = next
                    Ready.Go(next)
                }

                is PhoneFor.None -> {
                    Ready.KeyNotKept
                }

                is PhoneFor.KeyNotFound -> {
                    Ready.KeyNotFound
                }

                is PhoneFor.Bug -> {
                    Ready.Bug(found.broke)
                }
            }
        }

    override suspend fun tryAgain() =
        alone {
            val id = screen.id
            // The phone of a try would be taken from it, or closed for one with the other key. After
            // the try the host is shown once more anyway.
            if (id != null && id !in tries && !screen.triesNow()) shows(entries[id])
        }

    override suspend fun show(host: HostId) =
        alone {
            val entry = there[host]?.takeIf { it.stands == EntryStands.Paired }
            val before = screen.id
            if (entry != null && host != before) {
                entries.hold(entry.shownAs(there.nextShown()))
                shows(entries[host])
                // Not later: whoever goes back at once has to find it closed.
                if (before != null && before !in tries) phones.rest(before, entries[before])
            }
        }

    override suspend fun unpair(host: HostId): Boolean {
        var isGone: Boolean? = null
        while (isGone == null) {
            // The phone that is to ask the host would break off a try with it. The screens end one before
            // they come here, but it may take a moment to let go of the phone. Not waited for within
            // [alone], where it has to come to end.
            tries.haveEnded(host)
            isGone =
                alone {
                    val entry = there[host]
                    if (host in tries) null else entry == null || removing.begins(entry)
                }
        }
        return isGone
    }

    override suspend fun notPaired(
        host: HostId,
        instance: String,
    ): Unit =
        alone {
            // Looked at in here, where nobody pairs or turns the notices off meanwhile. One that the phone
            // is not paired with has no instance.
            val its =
                notices.hosts.value[host]
                    ?.now
                    ?.value
            if (its?.isFor(instance) == true) forgetting.begins(host)
        }

    override suspend fun describe(
        host: HostId,
        name: String,
        colour: HostColour,
    ): Saved =
        alone {
            val entry = there[host]?.described(shownName(name), colour)
            if (entry == null || !entries.save(entry)) return@alone Saved.Not
            screen.describe(entry.known())
            Saved.Yes(entry.known())
        }

    /** Shows this one, with a link unless it is being paired with just now. */
    private suspend fun shows(entry: Entry?) = screen.show(entry, isTried = entry?.id in tries)

    /**
     * Has somebody take a link to the host that rests, or says why not: [AskFailed.NotSent] where they may
     * come again.
     *
     * Nobody gets one while the app is open. That the link rests does not say that it is not: without a
     * network it rests too, and Android may have one for a job by then.
     *
     * The host that is shown is called over the link that rests there, since another one by the same phone
     * would end that for good. Any other host has one for this call alone.
     */
    private suspend fun lends(
        host: HostId,
        takes: (LinkAtRest) -> Unit,
    ): AskFailed? {
        if (wanted.value.isOpen || host in tries) return AskFailed.NotSent
        val entry = there[host]?.takeIf { it.stands == EntryStands.Paired }
        val kept = screen.linkTo(host)
        val own = if (kept == null) entry?.let { phones.keepsAtRest(it) } else null
        val lent =
            kept?.let { LinkAtRest(it) } ?: own?.let {
                LinkAtRest(it) {
                    it.end()
                    rest(host)
                }
            }
        lent?.let(takes)
        return AskFailed.NotDone.takeIf { lent == null }
    }

    /** Gives back what a host's phone uses that has nothing to do, without anybody waiting. */
    private fun rest(id: HostId) {
        scope.launch {
            alone {
                val entry = entries[id]
                val isUsed = id in tries || screen.isLinkedTo(id) || entry?.isLeaving == true
                if (!isUsed) phones.rest(id, entry)
            }
        }
    }

    private suspend fun <T> alone(does: suspend () -> T): T {
        started.join()
        return withContext(scope.coroutineContext + NonCancellable) { one.withLock { does() } }
    }

    /** What is done about a host that says "not paired", by whichever way that comes. */
    private inner class Forgetting {
        /** The hosts that said it, which the disk did not let the app forget yet. */
        val left = mutableSetOf<HostId>()

        /** Forgets the host, now or once the disk takes it. */
        suspend fun begins(id: HostId) {
            if (!forgets(id)) later.begins()
        }

        /** Saves what the disk did not take before, and says whether nothing of it is left. */
        suspend fun savesTheRest(): Boolean {
            val forgot = left.toList().map { forgets(it) }
            return entries.saveHeld() && false !in forgot
        }

        /** Whether the host is forgotten now. If not, everything is as it was. */
        private suspend fun forgets(id: HostId): Boolean {
            val tried = tries[id]
            val forgotten = there[id]?.forgotten(tried?.sealed, clock())
            val isDone = forgotten == null || entries.save(forgotten)
            if (isDone) left -= id else left += id
            // A try with the same host goes on with the phone, which rests after it.
            if (isDone && id == screen.id) {
                shows(forgotten)
            } else if (isDone && tried == null) {
                phones.rest(id, forgotten)
            }
            return isDone
        }
    }

    private inner class Hears : HearsOfHost {
        override suspend fun notPaired(link: StateFlow<Standing?>): Unit =
            alone {
                val id = screen.id
                if (id != null && screen.shows(link)) forgetting.begins(id)
            }

        /**
         * The app goes by it from now on, also where the disk does not take it yet: the list would else
         * tell of an older version than the user has just seen.
         */
        override suspend fun heard(
            id: HostId,
            said: HostSaid?,
            wasUp: Boolean,
        ): Long =
            alone {
                val now = clock()
                val entry = there[id]?.takeIf { it.stands == EntryStands.Paired }
                if (entry != null) entries.hold(entry.heard(now, said, wasUp))
                now
            }

        /**
         * What keeps the relays that the host names over a link which begins now.
         *
         * They may come once that link is over, and are true all the same. But not if a code was used
         * since: it names a newer list, which the host does not name again to a link that has it.
         *
         * The host names a list once, and is soon gone from the relays before. So one that the disk does
         * not take is held and saved later: with only the old one the next start would find nobody.
         */
        override fun keepsRelays(id: HostId): suspend (List<String>) -> Unit {
            val before = entries[id]?.pairing
            return { relays ->
                alone {
                    val entry = there[id]?.takeIf { it.stands == EntryStands.Paired }
                    if (entry != null && entry.pairing == before) {
                        entries.hold(entry.foundAt(relays))
                    }
                }
            }
        }
    }

    private inner class Left : ProfilesLeft {
        // One that is in use all the same, by an older app that knew nothing of this, stays.
        override suspend fun names(): Set<String> =
            alone {
                val used = entries.all().mapNotNull { it.profile }.toSet()
                entries.all().flatMap { it.left }.toSet() - used
            }

        // What the disk does not take is said again at the next start.
        override suspend fun areGone(names: Set<String>) =
            alone {
                entries
                    .all()
                    .filter { entry -> entry.left.any { it in names } }
                    .forEach { entries.save(it.without(names)) }
            }
    }

    private inner class Removing : RemovedHosts {
        override val now: StateFlow<List<RemovedHost>> = entries.forScreens.removed

        override suspend fun isRead(host: HostId) =
            alone {
                val entry = entries[host]
                if (entry?.removed == Removed.MayBeListed && !entry.isLeaving) {
                    entries.hold(entry.settled())
                }
            }

        /** Whether the phone has the host no more. The host is asked after that, if it can be. */
        suspend fun begins(entry: Entry): Boolean {
            val id = entry.id
            // One that said itself that the phone is not paired is not asked. It has the phone on no list,
            // unless it is by the key of a try that nobody knows the end of.
            val hasSaidSo = id in forgetting.left || entry.key == null
            val asks = if (hasSaidSo) null else asksOf(entry)
            val mayBeListed = entry.removed(isLeaving = asks != null)
            val isOffItsList = hasSaidSo && entry.askedKey == null
            val gone = if (isOffItsList) mayBeListed.settled() else mayBeListed
            if (!entries.save(gone)) return false
            forgetting.left -= id
            if (id == screen.id) shows(there.lastShown())
            if (asks != null) scope.launch { asks(id, asks) } else phones.rest(id, gone)
            return true
        }

        /** What is to ask the host, or null if it cannot be asked now. */
        private suspend fun asksOf(entry: Entry): Asks? {
            if (!wanted.value.isUp) return null
            val host = phones.rust.host(entry.id.bytes(), entry.relays) as? HostRead.Found
            val by = host?.let { phones.by(entry.id, entry.key) } as? PhoneFor.One
            return by?.let { Asks(it.phone, host.host, isAll = entry.askedKey == null) }
        }

        /** Asks once. The phone and its key go after that, whatever the host said. */
        @OptIn(ExperimentalCoroutinesApi::class)
        private suspend fun asks(
            id: HostId,
            asks: Asks,
        ) {
            // Given up where a link would rest: Android soon takes the network from the app then.
            val said =
                wanted
                    .map { it.isUp }
                    .distinctUntilChanged()
                    .mapLatest { if (it) asks.phone.unpair(asks.host) else Unpaired.NotConfirmed }
                    .first()
            alone {
                val entry = entries[id]
                // If the phone pairs with the host anew, that has closed this one. What is said of the
                // old key then says nothing of the new one.
                if (entry != null && phones.isOf(id, asks.phone)) {
                    val isOff = said is Unpaired.OffTheList && asks.isAll
                    entries.hold(if (isOff) entry.settled() else entry.notConfirmed())
                    phones.rest(id, entries[id])
                }
            }
        }
    }

    /** The phone that a host still knows, and where that host is. */
    private class Asks(
        val phone: Phone,
        val host: Host,
        /**
         * Whether the host can know the phone by no other key. It says only of the one that it is asked
         * by that this is off its list, and may have had a yes for that of a try.
         */
        val isAll: Boolean,
    )

    private inner class Try(
        private val id: HostId,
        private val by: PhoneFor.One,
        private val relays: List<String>,
    ) : Attempt {
        private var hostName: String? = null

        /** The key of this try, encrypted. */
        val sealed: ByteArray get() = by.sealed

        override val phone: Phone = by.phone

        override val known: KnownHost? = there[id]?.known()

        override suspend fun numberCame(hostName: String) =
            alone {
                this.hostName = shownName(hostName)
                val entry = entries[id]
                // For a later start of the app, which may find out about the yes.
                if (entry?.stands == EntryStands.Asked) entries.save(named(entry))
            }

        override suspend fun paired(): Saved =
            alone {
                val before = screen.id
                val entry = entries[id] ?: Entry.of(id)
                // One that the user removed is as new to them.
                val described = if (entry.isKnown) entry else named(entry)
                val profile = UUID.randomUUID().toString()
                val paired = described.paired(sealed, relays, there.nextShown(), profile)
                tries.ends(id, this)
                if (entries.save(paired)) {
                    forgetting.left -= id
                    shows(paired)
                    before?.let(::rest)
                    Saved.Yes(paired.known())
                } else {
                    after()
                    Saved.Not
                }
            }

        override suspend fun failed(why: PairFailed) =
            alone {
                // A later try with the same host uses the same phone and key, and goes on.
                if (tries.ends(id, this)) {
                    if (why.isFinal()) entries.endTry(id)
                    after()
                }
            }

        /** With the host's own name, and with a colour as if it was paired by now. */
        private fun named(entry: Entry): Entry =
            entry.described(hostName ?: entry.name, there.freeColour())

        /** Has everything go on as before the try. */
        private suspend fun after() {
            if (id == screen.id) shows(entries[id]) else rest(id)
        }
    }
}

/** Whether no yes can come of a try any more that ended like this, so that its key is of no use. */
internal fun PairFailed.isFinal(): Boolean =
    when (this) {
        is PairFailed.Used,
        is PairFailed.Expired,
        is PairFailed.Unanswered,
        is PairFailed.Refused,
        is PairFailed.Ended,
        -> true

        is PairFailed.NotKnown,
        is PairFailed.VersionsDoNotFit,
        is PairFailed.NotReached,
        is PairFailed.TryAgain,
        is PairFailed.Stopped,
        is Broke,
        -> false
    }
