package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unpaired
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.transformWhile
import kotlin.random.Random

private const val NOT_HERE = "keeping hosts needs none of this"

/** A Rust side that opens nothing, and notes what it is asked for. */
class MadeUpRust : Rust {
    /** Each phone that was made, in order. */
    val phones = mutableListOf<MadeUpPhone>()

    /** What [newKey] says instead of giving one, if anything. */
    var noKey: KeyRead? = null

    /** The links that are up or being made, of all phones. */
    val links get() = phones.mapNotNull { it.link }

    override val version = "1.2.3"

    override fun newKey(): KeyRead = noKey ?: KeyRead.Key(MadeUpKey(Random.nextBytes(32)))

    override fun key(bytes: ByteArray): KeyRead = KeyRead.Key(MadeUpKey(bytes.copyOf()))

    override fun code(text: String): CodeRead = error(NOT_HERE)

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead = if (relays.isEmpty()) HostRead.NoRelay else HostRead.Found(MadeUpHost(id, relays))

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = MadeUpPhone(key.bytes()).also { phones += it }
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
) : Phone {
    /** The link it keeps now. */
    var link: MadeUpLink? = null
        private set
    var closed = 0
        private set

    override fun keep(host: Host): Kept {
        link?.stop()
        return MadeUpLink(host) { link = null }.also { link = it }
    }

    override suspend fun unpair(host: Host): Unpaired = error(NOT_HERE)

    override suspend fun close() {
        closed++
        link?.stop()
    }

    /** As its pairing does, which ends what it did before. */
    override suspend fun pair(
        code: Code,
        name: String,
    ): Pair {
        link?.stop()
        return Pair.Known
    }
}

class MadeUpLink(
    val host: Host,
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

    fun stop() {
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

    /** Each [rest] and [tryNow], in order. */
    val looks = mutableListOf<String>()

    override fun tryNow() {
        looks += "try"
    }

    override fun rest() {
        looks += "rest"
        stands.value = Standing.Reaching(null)
    }
}

/** Turns every byte over and puts the host in front, so that a test sees what is bound to it. */
class MadeUpSafe : KeySafe {
    var seals = true
    var opens = true

    override fun seal(
        secret: ByteArray,
        host: HostId,
    ): ByteArray? = if (seals) host.bytes() + turned(secret) else null

    override fun open(
        sealed: ByteArray,
        host: HostId,
    ): ByteArray? {
        val own = sealed.copyOf(host.bytes().size).contentEquals(host.bytes())
        return if (opens && own) turned(sealed.drop(host.bytes().size).toByteArray()) else null
    }

    private fun turned(bytes: ByteArray) =
        ByteArray(bytes.size) { bytes[it].toInt().inv().toByte() }
}
