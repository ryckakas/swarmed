package dev.kauneckas.swarmed.pairing

import dev.kauneckas.swarmed.hosts.Attempt
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.ProfilesLeft
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.RemovedHosts
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.UnreadHosts
import dev.kauneckas.swarmed.hosts.madeUpFit
import dev.kauneckas.swarmed.notices.BeforeTheProof
import dev.kauneckas.swarmed.notices.CallsAtRest
import dev.kauneckas.swarmed.notices.NoticesDisk
import dev.kauneckas.swarmed.notices.NoticesOfHosts
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import dev.kauneckas.swarmed.rust.Pairing
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow

private const val NOT_HERE = "pairing needs none of this"

/** A Rust side that reads every text as [reads] says. */
class ScriptedRust(
    var reads: (String) -> CodeRead = { CodeRead.NotOne },
) : Rust {
    override val version = "1.2.3"

    override fun code(text: String): CodeRead = reads(text)

    override fun fit(speaks: List<UInt>): Fit = madeUpFit(speaks)

    /** What it reads in a push. */
    var readsPush: (ByteArray) -> Pushed = { error(NOT_HERE) }

    override fun pushed(decrypted: ByteArray): Pushed = readsPush(decrypted)

    override fun newKey(): KeyRead = error(NOT_HERE)

    override fun key(bytes: ByteArray): KeyRead = error(NOT_HERE)

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead = error(NOT_HERE)

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = error(NOT_HERE)
}

/** Hosts that do what a test says, and note in [log] what they, the phone and a pairing were told. */
class ScriptedHosts : Hosts {
    val log = mutableListOf<String>()
    override val shown = MutableStateFlow<Shown>(Shown.Nobody)
    override val all = MutableStateFlow(emptyList<KnownHost>())

    /** What the phone hears from the host. The test says it, and until then the host is called. */
    var hears = CompletableDeferred<Pair>()

    /** What [ready] says instead of going, if anything. */
    var notReady: Ready? = null

    /** The host, if the phone has it already. */
    var known: KnownHost? = null
    var keeps = true

    /** Whether the phone has been closed. It waits for the host to hear of it, a moment at most. */
    var closed = CompletableDeferred(Unit)

    /** Whether the shown host has been read again. */
    var triedAgain = CompletableDeferred(Unit)
    val codes = mutableListOf<Code>()
    var described: KnownHost? = null

    /** What [namesInUse] gives. */
    var inUse: Set<String>? = emptySet()

    /** What [profilesLeft] names. */
    val left = mutableSetOf<String>()

    /** What [profilesLeft] waits for before it names any. */
    var looksForLeft: suspend () -> Unit = {}

    /** Shows this one, which is in [all] by then with what is known of it now. */
    fun shows(now: Shown.OnHost) {
        knows(now.host)
        shown.value = now
    }

    /** Has [host] be in [all] as it is now, in place of what was known of it before. */
    fun knows(host: KnownHost) {
        all.value = (all.value.filter { it.id != host.id } + host).sortedBy { it.name }
    }

    /** What [namesInUse] waits for once it has looked. */
    var looked: suspend () -> Unit = {}

    override suspend fun namesInUse(): Set<String>? = inUse.also { looked() }

    override val profilesLeft =
        object : ProfilesLeft {
            override suspend fun names(): Set<String> {
                looksForLeft()
                return left.toSet()
            }

            override suspend fun areGone(names: Set<String>) {
                left -= names
            }
        }

    override suspend fun ready(
        code: Code,
        mayLoseOthers: Boolean,
    ): Ready {
        log += if (mayLoseOthers) "ready, the others may be lost" else "ready"
        codes += code
        return notReady ?: Ready.Go(Scripted())
    }

    override suspend fun tryAgain() {
        log += "try again"
        triedAgain.await()
    }

    /** What is shown once [show] was asked for a host, before the old link is [letGo]. */
    var showing: (HostId) -> Unit = {}

    /** Whether the link of the host before is closed, for which [show] waits. */
    var letGo = CompletableDeferred(Unit)

    override suspend fun show(host: HostId) {
        log += "show"
        showing(host)
        letGo.await()
    }

    /** Who is gone, and who is shown after it, once the host was unpaired. */
    var unpairing: suspend (HostId) -> Unit = {}

    override suspend fun unpair(host: HostId): Boolean {
        log += "unpair"
        unpairing(host)
        return keeps
    }

    override suspend fun notPaired(
        host: HostId,
        instance: String,
    ) {
        log += "not paired by $instance"
        saysNotPaired(host)
    }

    /** What becomes of a host by the last push for it. */
    var saysNotPaired: suspend (HostId) -> Unit = {}

    /** What [removed] has. */
    val gone = MutableStateFlow(emptyList<RemovedHost>())

    override val removed =
        object : RemovedHosts {
            override val now = gone

            override suspend fun isRead(host: HostId) {
                log += "is read"
                gone.value = gone.value.filter { it.id != host }
            }
        }

    /** What a host says that is told of an address at rest. None is, but by a test that says so. */
    var toldAtRest: suspend (HostId, PushRegistration) -> PushDone = { _, _ -> error(NOT_HERE) }

    @BeforeTheProof
    override val atRest = CallsAtRest { host, to, _ -> toldAtRest(host, to) }

    /** What [notices] has. */
    internal val kept = MutableStateFlow(emptyMap<HostId, NoticesDisk>())

    /** Those whose files could not be read. */
    var unread = UnreadHosts(emptySet(), emptySet())

    override val notices =
        object : NoticesOfHosts {
            override val hosts = kept

            override suspend fun all() = kept.value

            override suspend fun unread() = this@ScriptedHosts.unread
        }

    override suspend fun describe(
        host: HostId,
        name: String,
        colour: HostColour,
    ): Saved {
        log += "describe"
        if (!keeps) return Saved.Not
        return Saved.Yes(KnownHost(host, name, colour, Stands.Paired).also { described = it })
    }

    fun asks(
        number: String = "4815",
        hostName: String = "Studio",
    ): ScriptedPairing =
        ScriptedPairing(number, hostName, log).also { hears.complete(Pair.Asked(it)) }

    private inner class Scripted : Attempt {
        override val known = this@ScriptedHosts.known
        private var called = ""
        override val phone: Phone =
            object : Phone {
                override suspend fun pair(
                    code: Code,
                    name: String,
                ): Pair {
                    log += "pair as $name"
                    return hears.await()
                }

                override fun keep(
                    host: Host,
                    atRest: Boolean,
                ): Kept = error(NOT_HERE)

                override suspend fun unpair(host: Host): Unpaired = error(NOT_HERE)

                override suspend fun close() {
                    log += "close"
                    closed.await()
                }
            }

        override suspend fun numberCame(hostName: String) {
            log += "number came"
            called = hostName
        }

        override suspend fun paired(): Saved {
            log += "paired"
            if (!keeps) return Saved.Not
            return Saved.Yes(known ?: host(called))
        }

        override suspend fun failed(why: PairFailed) {
            log += "failed: $why"
        }
    }

    companion object {
        fun host(
            name: String,
            stands: Stands = Stands.Paired,
        ) = KnownHost(HostId(ByteArray(32) { 7 }), name, HostColour.Blue, stands)
    }
}

class ScriptedPairing(
    override val number: String,
    override val hostName: String,
    private val log: MutableList<String>,
) : Pairing {
    /** What the host's user answers. */
    val answer = CompletableDeferred<Paired>()

    override suspend fun answered(): Paired = answer.await()

    override fun tryNow() {
        log += "try now"
    }

    override fun end() {
        log += "end"
        answer.complete(PairFailed.Stopped)
    }
}

/** A camera that ends as the test says. */
class ScriptedScanner : CodeScanner {
    var comes = CompletableDeferred<Scanned>()
    var scans = 0
    var fetches = 0

    override suspend fun scan(): Scanned {
        scans++
        return comes.await()
    }

    override suspend fun fetch() {
        fetches++
    }

    fun says(scanned: Scanned) {
        comes.complete(scanned)
    }
}
