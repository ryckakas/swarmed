package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.StateFlow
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
 *   is, and has its key beside the old one if that cannot be read.
 * - **One link at a time,** to the host that is shown. A try with another host leaves it alone; one
 *   with the same host ends it, since a phone does one thing at a time, and it is kept again after.
 * - **There is a link only while it is [Wanted]:** it rests else, and is tried at once when something
 *   changed that may help. One that ended is kept [Anew] where that may help by itself.
 * - **A host is looked for where it said last,** whether by a code or over a link. What it names over
 *   a link counts at once, and is on the disk as soon as that takes it, for the next start. The link
 *   itself goes by it already.
 * - **"Not paired" over the link that is kept has the phone forget the host,** and nothing else does.
 *   One write takes the key, the relays and all but [KnownHost] from the disk ([Entry.forgotten]), so
 *   the app may be killed at any moment. The rest follows from it: the phone here goes at once, and
 *   what the host's page left goes as `HostPages` hears of it, or at the next start. If the disk does
 *   not take that write, nothing is forgotten yet, and it is tried again.
 * - **One thing at a time in here,** and none is broken off halfway when who asked for it goes.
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
) : Hosts {
    private val files = HostFiles(directory)
    private val entries = Entries(files)
    private val screen: ShownHost =
        ShownHost(phones, scope, wanted, Hears())

    /** The last try with each host, until it has ended. */
    private val tries = mutableMapOf<HostId, Try>()

    /** How often the phone was paired with each host by a code, since the app started. */
    private val codesUsed = mutableMapOf<HostId, Int>()

    /** The hosts that said "not paired", which the disk did not let the app forget yet. */
    private val unforgotten = mutableSetOf<HostId>()
    private val later = Later(scope) { alone { savesTheRest() } }
    private val one = Mutex()

    override val profilesLeft: ProfilesLeft = Left()

    override val shown: StateFlow<Shown> = screen.now

    override val all: StateFlow<List<KnownHost>> = entries.now

    init {
        val anew =
            Anew(screen.now, wanted) { ended ->
                alone {
                    val id = screen.id
                    val isFree = id != null && id !in tries
                    if (isFree && screen.shows(ended)) screen.show(entries[id])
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
                unforgotten +=
                    entries
                        .known()
                        .filter { it.stands == EntryStands.Unpaired && !it.isForgotten }
                        .map { it.id }
                if (!savesTheRest()) later.begins()
                screen.show(entries.lastShown())
            }
        }

    override suspend fun namesInUse(): Set<String>? =
        alone {
            val unpaired = entries.known().filter { it.stands == EntryStands.Unpaired }
            files.names()?.minus(unpaired.map { it.id.hashed() }.toSet())
        }

    override suspend fun ready(code: Code): Ready =
        alone {
            val id = HostId(code.host.id)
            when (val found = phoneFor(id, code.host.relays)) {
                is PhoneFor.One -> {
                    val next = Try(id, found, code.host.relays)
                    tries[id] = next
                    Ready.Go(next)
                }

                is PhoneFor.None -> {
                    Ready.KeyNotKept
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
            if (id != null && id !in tries && !screen.triesNow()) screen.show(entries[id])
        }

    override suspend fun describe(
        host: HostId,
        name: String,
        colour: HostColour,
    ): Saved =
        alone {
            val entry = entries.known(host)?.described(shownName(name), colour)
            if (entry == null || !entries.save(entry)) return@alone Saved.Not
            screen.describe(entry.known())
            Saved.Yes(entry.known())
        }

    /** The phone by the key that the host knows, by that of an earlier try, or by a new one. */
    private suspend fun phoneFor(
        id: HostId,
        relays: List<String>,
    ): PhoneFor {
        val entry = entries[id] ?: Entry.of(id)
        val keep = { sealed: ByteArray -> entries.save(entry.asked(sealed, relays, clock())) }

        val known = phones.by(id, entry.key)
        if (known !is PhoneFor.None) return known

        val asked = phones.by(id, entry.askedKey)
        // That it cannot be noted when this try began takes nothing from the key, which is kept.
        if (asked is PhoneFor.One) keep(asked.sealed)
        return if (asked is PhoneFor.None) phones.new(id, keep) else asked
    }

    /** Whether the host is forgotten now. If not, everything is as it was. */
    private suspend fun forgets(id: HostId): Boolean {
        val tried = tries[id]
        val forgotten = entries.known(id)?.forgotten(tried?.sealed, clock())
        val isDone = forgotten == null || entries.save(forgotten)
        if (isDone) unforgotten -= id else unforgotten += id
        // A try with the same host goes on with the phone, which rests after it.
        if (isDone && id == screen.id) {
            screen.show(forgotten, rests = tried == null)
        } else if (isDone && tried == null) {
            phones.rest(id, forgotten)
        }
        return isDone
    }

    /** Saves what the disk did not take before, and says whether nothing of it is left. */
    private suspend fun savesTheRest(): Boolean {
        val forgot = unforgotten.toList().map { forgets(it) }
        return entries.saveHeld() && false !in forgot
    }

    /** Gives back what a host's phone uses that has nothing to do, without anybody waiting. */
    private fun rest(id: HostId) {
        scope.launch {
            alone { if (id !in tries && !screen.isLinkedTo(id)) phones.rest(id, entries[id]) }
        }
    }

    private suspend fun <T> alone(does: suspend () -> T): T {
        started.join()
        return withContext(scope.coroutineContext + NonCancellable) { one.withLock { does() } }
    }

    private inner class Hears : HearsOfHost {
        override suspend fun notPaired(link: StateFlow<Standing?>): Unit =
            alone {
                val id = screen.id
                if (id != null && screen.shows(link) && !forgets(id)) later.begins()
            }

        /** On the disk if that takes it. If not, only the next start knows less. */
        override suspend fun answered(id: HostId): Long =
            alone {
                val now = clock()
                val entry = entries.known(id)?.takeIf { it.stands == EntryStands.Paired }
                if (entry != null) entries.save(entry.answered(now))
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
            val before = codesUsed[id]
            return { relays ->
                alone {
                    val entry = entries.known(id)?.takeIf { it.stands == EntryStands.Paired }
                    if (entry != null && codesUsed[id] == before) {
                        if (!entries.hold(entry.foundAt(relays))) later.begins()
                    }
                }
            }
        }
    }

    private inner class Left : ProfilesLeft {
        // One that is in use all the same, by an older app that knew nothing of this, stays.
        override suspend fun names(): Set<String> =
            alone {
                val used = entries.known().mapNotNull { it.profile }.toSet()
                entries.known().flatMap { it.left }.toSet() - used
            }

        // What the disk does not take is said again at the next start.
        override suspend fun areGone(names: Set<String>) =
            alone {
                entries
                    .known()
                    .filter { entry -> entry.left.any { it in names } }
                    .forEach { entries.save(it.without(names)) }
            }
    }

    private inner class Try(
        private val id: HostId,
        private val by: PhoneFor.One,
        private val relays: List<String>,
    ) : Attempt {
        private var hostName: String? = null

        /** The key of this try, encrypted. */
        val sealed: ByteArray get() = by.sealed

        override val phone: Phone = by.phone

        override val known: KnownHost? = entries.known(id)?.known()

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
                val described = if (entry.stands == EntryStands.Asked) named(entry) else entry
                val profile = UUID.randomUUID().toString()
                val paired = described.paired(sealed, relays, entries.nextShown(), profile)
                tries.remove(id, this)
                if (entries.save(paired)) {
                    codesUsed.merge(id, 1, Int::plus)
                    unforgotten -= id
                    screen.show(paired)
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
                if (tries.remove(id, this)) {
                    if (why.isFinal()) entries.endTry(id)
                    after()
                }
            }

        /** With the host's own name, and with a colour as if it was paired by now. */
        private fun named(entry: Entry): Entry =
            entry.described(hostName ?: entry.name, entries.freeColour())

        /** Has everything go on as before the try. */
        private suspend fun after() {
            if (id == screen.id) screen.show(entries[id]) else rest(id)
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
