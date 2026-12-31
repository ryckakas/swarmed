package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.Pushes
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.withContext
import kotlin.coroutines.suspendCoroutine

internal const val A_KEY = "the first key of a host"
internal const val ANOTHER_KEY = "the second key of a host"
internal val ALL_KINDS_ON = AndroidLets(showAny = true, off = emptySet())

internal fun refused(status: Int) = PushFailed.Asked(AskFailed.Refused(status, "in its words"))

/**
 * One process of the app, which Android kills after so many [steps]: right before something is done
 * outside of it, or right after, before the app hears of it. From then on it does nothing any more.
 */
internal class Life(
    private var steps: Int = Int.MAX_VALUE,
) {
    /** Whether it had more to do than it had steps. */
    var wasKilled = false
        private set
    private var isOver = false

    /** Another start of the app takes its place. */
    fun ends() {
        isOver = true
    }

    private suspend fun goesOn() {
        if (!isOver && steps-- <= 0) {
            wasKilled = true
            isOver = true
        }
        if (isOver) suspendCoroutine<Nothing> {}
    }

    /** Has it done, if the app lives that long. */
    suspend fun <T> does(what: suspend () -> T): T {
        goesOn()
        return what().also { goesOn() }
    }
}

/** The push service, which goes on whatever becomes of the app. */
internal class MadeUpGoogle {
    /** The addresses that work, by the names of their instances. */
    val works = mutableMapOf<String, PushAddress>()
    val dead = mutableSetOf<String>()

    /** The key that each address was given out for. */
    val signers = mutableMapOf<String, String>()

    /** What it says instead of giving an address, once it is ready to. */
    var says: suspend () -> AddressGot? = { null }
    var asked = 0

    fun by(life: Life) =
        object : PushAddresses {
            override suspend fun address(instance: Instance): AddressGot =
                life.does {
                    asked++
                    says() ?: AddressGot.Got(works.getOrPut(instance.name) { gives(instance) })
                }

            override suspend fun giveUp(instance: Instance) =
                life.does { works[instance.name]?.let { dies(it.address) } ?: Unit }
        }

    fun dies(address: String) {
        works.values.removeIf { it.address == address }
        dead += address
    }

    /** Gives the instance of this [name] another address by itself. The one before is dead then. */
    fun changes(name: String): PushAddress {
        val before = works.getValue(name).address
        val now = gives(Instance(name, signers.getValue(before)))
        dies(before)
        works[name] = now
        return now
    }

    private fun gives(instance: Instance): PushAddress {
        val number = signers.size + 1
        signers["address $number"] = instance.signer
        return PushAddress("address $number", "key $number", "secret $number")
    }
}

/** A host, which goes on too. It does what a true one does, unless it [says] something else first. */
internal class MadeUpHost(
    private val google: MadeUpGoogle,
) {
    var isOn = true
    var key = A_KEY
    var registered: PushRegistration? = null
    val told = mutableListOf<PushRegistration>()
    var timesAsked = 0
    var timesEnded = 0

    /** What it answers instead of doing what it is asked, or null to do it. */
    var standing: suspend () -> PushStood? = { null }
    var registers: suspend () -> PushDone? = { null }
    var tried: suspend () -> PushTried = { PushTried.Sent }

    fun by(life: Life) =
        object : Pushes {
            override suspend fun pushStanding(): PushStood =
                life.does {
                    timesAsked++
                    standing() ?: PushStood.Stands(isOn, key.takeIf { isOn }, isRegistered())
                }

            override suspend fun pushRegister(to: PushRegistration): PushDone =
                life.does {
                    told += to
                    // A true host cannot tell, and would take it.
                    check(to.address !in google.dead) { "the host was told a dead address" }
                    registers() ?: takes(to)
                }

            override suspend fun pushEnd(): PushDone =
                life.does {
                    timesEnded++
                    registered = null
                    PushDone.Done
                }

            override suspend fun pushTry(): PushTried = life.does { tried() }
        }

    fun takes(to: PushRegistration): PushDone {
        val isFit = isOn && to.signer == key
        if (isFit) registered = to
        return if (isFit) PushDone.Done else refused(STANDS_OTHERWISE)
    }

    /** Google took the address away, and the host found out as it sent something there. */
    fun findsItDead() {
        google.dies(checkNotNull(registered).address)
        registered = null
    }

    private fun isRegistered() = registered?.signer == key
}

/** The disk of the phone, with what is kept of one host. */
internal class MadeUpDisk {
    val now = MutableStateFlow(KeptNotices())
    var isFull = false
    var writes = 0
        private set

    fun by(life: Life) =
        object : NoticesDisk {
            // Of this start of the app, as no lock outlives a killed one.
            private val one = Mutex()

            override val now: StateFlow<KeptNotices> = this@MadeUpDisk.now

            override suspend fun change(does: (KeptNotices) -> KeptNotices): Boolean =
                withContext(NonCancellable) {
                    // Only one that writes takes a moment, in which the app may be killed.
                    one.withLock {
                        val before = now.value
                        val next = does(before)
                        if (next === before) return@withLock true
                        life.does {
                            writes++
                            if (!isFull) this@MadeUpDisk.now.value = next
                        }
                        !isFull
                    }
                }
        }
}

/** One host with all that is around it, and the app from one start to the next. */
@OptIn(ExperimentalCoroutinesApi::class)
internal class World(
    private val test: TestScope,
    val google: MadeUpGoogle = MadeUpGoogle(),
    /** What its instances are called. */
    private val name: String = "instance",
) {
    val host = MadeUpHost(google)
    val disk = MadeUpDisk()
    val kept: KeptNotices get() = disk.now.value
    private var made = 0
    private var life: Life? = null

    inner class App(
        val life: Life,
        version: String,
    ) {
        // No child of the test's: what a killed app was at never ends.
        private val scope =
            CoroutineScope(SupervisorJob() + StandardTestDispatcher(test.testScheduler))
        private val own = disk.by(life)
        private val steps = DoesSteps(google.by(life), own, version) { "$name ${++made}" }
        private val registering = Registering(steps, own, scope, ALL_KINDS_ON)

        val stand: NoticesStand
            get() {
                var last: NoticesStand? = null
                scope.launch { last = registering.stands.first() }
                test.runCurrent()
                return checkNotNull(last)
            }

        fun does(what: suspend Registering.() -> Unit): App {
            scope.launch { registering.what() }
            test.runCurrent()
            return this
        }

        /** What the push service has to say comes in without any of the rest. */
        fun hears(what: suspend NoticesDisk.() -> Unit) = does { own.what() }

        fun linked() = does { linked(host.by(life)) }

        fun turns(isOn: Boolean) = does { turns(isOn) }

        fun tries(): SampleCame? {
            var came: SampleCame? = null
            does { came = tries() }
            return came
        }
    }

    /** The app starts, and is killed after so many [steps]. What it had before is over. */
    fun starts(
        steps: Int = Int.MAX_VALUE,
        version: String = "1",
    ): App {
        life?.ends()
        return App(Life(steps).also { life = it }, version).does { tidies() }
    }

    /** The app with a link and with the notices on, all set up. */
    fun setUp(): App = starts().linked().turns(true)

    /** That the host sends to this phone, and that nothing is left of any address before. */
    fun assertSetUp(why: String = "") {
        val place = checkNotNull(kept.place) { why }
        val address = checkNotNull(place.address) { why }
        check(host.registered?.address == address.address) { "$why: the host has another address" }
        check(google.signers[address.address] == host.key) { "$why: it is for another key" }
        check(google.works.keys == setOf(place.instance.name)) { "$why: ${google.works.keys}" }
        check(place.hostHas == HostHas.Yes && kept.left.isEmpty()) { "$why: $kept" }
    }

    /** That nothing is left of any address, here, at Google or on the host. */
    fun assertNothingLeft(why: String = "") {
        check(kept.place == null && kept.left.isEmpty()) { "$why: $kept" }
        check(google.works.isEmpty()) { "$why: ${google.works.keys}" }
        check(host.registered == null) { "$why: the host still sends" }
    }
}
