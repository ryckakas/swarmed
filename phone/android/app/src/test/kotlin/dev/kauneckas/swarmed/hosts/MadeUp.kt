package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Pushes
import dev.kauneckas.swarmed.rust.RegisteringAtRest
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.transformWhile
import kotlinx.coroutines.launch
import java.util.Collections
import kotlin.random.Random

private const val NOT_HERE = "keeping hosts needs none of this"
private const val KEEPS_AT_REST = "keeps at rest"

/** A Rust side that opens nothing, and notes what it is asked for. */
class MadeUpRust : Rust {
    /** Each phone that was made, in order. */
    val phones = mutableListOf<MadeUpPhone>()

    /** What was asked of the phones, in order, each named by its place in [phones]. */
    val calls = mutableListOf<String>()

    /** How many phones with one key were ever open at once. A second would take the relay from it. */
    var mostWithOneKey = 0
        private set

    /** What each phone waits for as it closes, as Rust does until the host has heard of it. */
    var closes: suspend () -> Unit = {}

    /** Called as a link begins, before anything listens to that. */
    var keeping: () -> Unit = {}

    /** What a host says that is asked to take the phone off its list. Until then it says nothing. */
    var unpairs: suspend (Host) -> Unpaired = { awaitCancellation() }

    /** What a host says that is told of an address at rest. Until then it says nothing. */
    var toldAtRest: suspend (Host, PushRegistration) -> PushDone = { _, _ -> awaitCancellation() }

    /** The hosts that were called at rest, in order. */
    val calledAtRest = mutableListOf<HostId>()

    /** Whether all of such a call has gone out, so that nobody knows what came of it if it ends. */
    var hasGoneOut = false

    /** Whether the host has let the phone in. If the link ends under the call, nobody knows from then on. */
    var hasLetIn = false

    /** What [newKey] says instead of giving one, if anything. */
    var noKey: KeyRead? = null

    /** The links that are up or being made, of all phones. */
    val links get() = phones.mapNotNull { it.link }

    override val version = "1.2.3"

    override fun newKey(): KeyRead = noKey ?: KeyRead.Key(MadeUpKey(Random.nextBytes(32)))

    override fun key(bytes: ByteArray): KeyRead = KeyRead.Key(MadeUpKey(bytes.copyOf()))

    override fun code(text: String): CodeRead = error(NOT_HERE)

    override fun fit(speaks: List<UInt>): Fit = madeUpFit(speaks)

    /** What it reads in a push. */
    var reads: (ByteArray) -> Pushed = { error(NOT_HERE) }

    override fun pushed(decrypted: ByteArray): Pushed = reads(decrypted)

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead = if (relays.isEmpty()) HostRead.NoRelay else HostRead.Found(MadeUpHost(id, relays))

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = MadeUpPhone(key.bytes(), this).also { phones += it }

    internal fun hears(
        phone: MadeUpPhone,
        what: String,
    ) {
        calls += "${phones.indexOf(phone)} $what"
        counts()
    }

    /** Looks at which phones are open, whenever one may have opened something. */
    internal fun counts() {
        val open = phones.filter { it.isOpen }
        val withOneKey = open.maxOfOrNull { one -> open.count { it.key.contentEquals(one.key) } }
        mostWithOneKey = maxOf(mostWithOneKey, withOneKey ?: 0)
    }
}

class MadeUpKey(
    private val bytes: ByteArray,
) : PhoneKey() {
    override fun bytes(): ByteArray = bytes.copyOf()
}

class MadeUpHost(
    override val id: ByteArray,
    override val relays: List<String>,
) : Host()

/** The code of the host whose ID is made of [number]. */
class MadeUpCode(
    number: Int,
    vararg relays: String = arrayOf("https://relay-$number.example"),
) : Code() {
    override val host = MadeUpHost(ByteArray(32) { number.toByte() }, relays.toList())
}

class MadeUpPhone(
    val key: ByteArray,
    private val rust: MadeUpRust,
) : Phone {
    /**
     * Whether it has an endpoint: from the first call on until it has closed. A link that begins at
     * rest is no call before it is tried.
     */
    var isOpen = false
        private set

    /** What it is asked over [unpair], as long as nothing else was. */
    private var leaving: CompletableDeferred<Unpaired>? = null

    /** The link it keeps now. */
    var link: MadeUpLink? = null
        private set
    var closed = 0
        private set

    override fun keep(
        host: Host,
        atRest: Boolean,
    ): Kept {
        begins(if (atRest) KEEPS_AT_REST else "keeps")
        rust.keeping()
        val calls: suspend (PushRegistration) -> PushDone = { callsAtRest(host, it) }
        val tellsAtRest = { to: PushRegistration -> MadeUpCall(rust) { calls(to) } }
        return MadeUpLink(host, atRest, ::opens, tellsAtRest) { link = null }.also { link = it }
    }

    private fun opens() {
        isOpen = true
        rust.counts()
    }

    /** Over a connection that is gone by the time that anybody hears what came of it. */
    private suspend fun callsAtRest(
        host: Host,
        to: PushRegistration,
    ): PushDone {
        val turn = begun
        rust.calledAtRest += HostId(host.id)
        rust.hears(this, "calls at rest")
        opens()
        return try {
            rust.toldAtRest(host, to)
        } finally {
            // Unless something else has begun by now.
            if (turn == begun && link?.rests == true) isOpen = false
        }
    }

    /** As Rust does: over once the host answers, or the phone is asked for something else. */
    override suspend fun unpair(host: Host): Unpaired {
        begins("unpairs")
        val over = CompletableDeferred<Unpaired>().also { leaving = it }
        return coroutineScope {
            val asks = launch { over.complete(rust.unpairs(host)) }
            over.await().also { asks.cancel() }
        }
    }

    override suspend fun close() {
        closed++
        begins("closes")
        rust.closes()
        isOpen = false
        rust.hears(this, "is closed")
    }

    /** How often it was asked for something else than before. */
    private var begun = 0

    /** Ends what it did before. */
    private fun begins(what: String) {
        begun++
        // To close one that is closed opens nothing either.
        isOpen = isOpen || what !in setOf("closes", KEEPS_AT_REST)
        rust.hears(this, what)
        link?.stop()
        leaving?.complete(Unpaired.NotConfirmed)
        leaving = null
    }

    override suspend fun pair(
        code: Code,
        name: String,
    ): Pair {
        begins("pairs")
        return Pair.Known
    }
}

class MadeUpLink(
    val host: Host,
    val beganAtRest: Boolean,
    private val opens: () -> Unit,
    private val tellsAtRest: (PushRegistration) -> MadeUpCall,
    private val ended: () -> Unit,
) : Kept {
    private val stands = MutableStateFlow<Standing>(Standing.Reaching(null))

    override val standing: Flow<Standing> =
        stands.transformWhile {
            emit(it)
            it is Standing.Reaching || it is Standing.Up
        }

    private val told = Channel<RelaysTold>(Channel.UNLIMITED)

    /** Gives what was told before the end also after it, and then ends, as Rust does. */
    override val relays: Flow<RelaysTold> = told.receiveAsFlow()

    fun says(standing: Standing) {
        stands.value = standing
    }

    fun tells(what: RelaysTold) {
        told.trySend(what).getOrThrow()
    }

    /** The host says that it is found at [relays] from now on. */
    fun names(vararg relays: String) {
        tells(RelaysTold.Changed(MadeUpHost(host.id, relays.toList())))
    }

    /** Whether it rests, as Rust sees it. */
    var rests = beganAtRest
        private set
    private var call: MadeUpCall? = null
    private var hasEnded = false

    /** One at a time, and only while it rests. */
    override fun pushRegisterAtRest(to: PushRegistration): RegisteringAtRest {
        val isFree = rests && call?.isOver != false && stands.value is Standing.Reaching
        val next = tellsAtRest(to)
        if (isFree) call = next else next.isRefused()
        return next
    }

    /** Once: by the time that it is ended again, its phone may keep another. */
    fun stop() {
        if (hasEnded) return
        hasEnded = true
        call?.isCutOff()
        told.close()
        if (stands.value !is Standing.Over) stands.value = Standing.Stopped
        ended()
    }

    override fun end() = stop()

    var answers: (Request) -> Asked = { error(NOT_HERE) }
    var comesOf: (Press) -> CameOf = { error(NOT_HERE) }
    var tells: Flow<Heard>? = null

    override suspend fun ask(request: Request): Asked = answers(request)

    override val events: Flow<Heard> get() = tells ?: error(NOT_HERE)

    override suspend fun cameOf(press: Press): CameOf = comesOf(press)

    /** Who answers what is asked about notices. */
    var notices: Pushes? = null
    private val pushes get() = notices ?: error(NOT_HERE)

    override suspend fun pushStanding(): PushStood = pushes.pushStanding()

    override suspend fun pushRegister(to: PushRegistration): PushDone = pushes.pushRegister(to)

    override suspend fun pushEnd(): PushDone = pushes.pushEnd()

    override suspend fun pushTry(): PushTried = pushes.pushTry()

    /** Each [rest] and [tryNow], in order. */
    val looks = mutableListOf<String>()

    override fun tryNow() {
        looks += "try"
        rests = false
        call?.end()
        if (stands.value is Standing.Reaching || stands.value is Standing.Up) opens()
    }

    override fun rest() {
        looks += "rest"
        rests = true
        stands.value = Standing.Reaching(null)
    }
}

/** It goes on only while somebody waits for what comes of it, as the app does. */
class MadeUpCall(
    private val rust: MadeUpRust,
    private val calls: suspend () -> PushDone,
) : RegisteringAtRest {
    private val came = CompletableDeferred<PushDone>()
    val isOver get() = came.isCompleted

    override suspend fun answered(): PushDone =
        coroutineScope {
            val asks = if (isOver) null else launch { came.complete(calls()) }
            came.await().also { asks?.cancel() }
        }

    override fun end() = endsAs(isCertain = !rust.hasGoneOut)

    /** The link ended under it, and nobody is left who could say how far it got. */
    fun isCutOff() = endsAs(isCertain = !rust.hasLetIn && !rust.hasGoneOut)

    private fun endsAs(isCertain: Boolean) {
        val why = if (isCertain) AskFailed.NotSent else AskFailed.NoAnswer
        came.complete(PushFailed.Asked(why))
    }

    fun isRefused() {
        came.complete(PushFailed.Asked(AskFailed.NotSent))
    }
}

/**
 * Turns every byte over, by which key it has, and puts what it is bound to in front, so that a test sees
 * that. Behind it stands which key it was, since no other opens it.
 */
class MadeUpSafe : KeySafe {
    @Volatile
    override var keysMade = 0
        private set

    /** How long each thing was that it encrypted. */
    val lengths: MutableList<Int> = Collections.synchronizedList(mutableListOf())
    var seals = true
    var opens = true

    /**
     * Whether it finds its key as it looks for it. It is not gone if not, and a test can have it found
     * again. But the Keystore is back as soon as a key is made, and that one takes its place.
     */
    var findsKey = true

    /** Whether there is none where it finds none, as since Android 12. */
    var missingIsCertain = true

    /** How often it was asked to open something. */
    var opened = 0
        private set

    /** From now on it has another key. */
    fun replacesKey() {
        keysMade++
        findsKey = true
    }

    /** Called before it encrypts something. */
    var before: () -> Unit = {}

    override fun seal(
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray? {
        before()
        if (!seals) return null
        if (!findsKey) replacesKey()
        lengths += secret.size
        return boundTo + turned(secret) + keysMade.toByte()
    }

    override fun sealWithKept(
        secret: ByteArray,
        boundTo: ByteArray,
    ): Sealed =
        when {
            !findsKey && !missingIsCertain -> Sealed.KeyNotFound
            else -> seal(secret, boundTo)?.let(Sealed::With) ?: Sealed.Not
        }

    /** Called before it opens something. */
    var beforeOpening: () -> Unit = {}

    override fun open(
        sealed: ByteArray,
        boundTo: ByteArray,
    ): ByteArray? {
        beforeOpening()
        opened++
        val own = sealed.copyOf(boundTo.size).contentEquals(boundTo)
        val can = opens && findsKey && own && sealed.last() == keysMade.toByte()
        return if (can) turned(sealed.copyOfRange(boundTo.size, sealed.size - 1)) else null
    }

    private fun turned(bytes: ByteArray) =
        ByteArray(bytes.size) { (bytes[it].toInt().inv() xor keysMade).toByte() }
}
