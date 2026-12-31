package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.UnreadHosts
import kotlinx.coroutines.CompletableJob
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent

/** What the tests share that tell hosts of another address with the app closed: some hosts, set up. */
@OptIn(ExperimentalCoroutinesApi::class)
internal class OwedHosts(
    private val test: TestScope,
    vararg names: String = arrayOf("Studio"),
) {
    private val google = MadeUpGoogle()
    private val each = names.associateWith { World(test, google, it) }

    /** The first of them. */
    val world get() = each.values.first()

    operator fun get(name: String): World = each.getValue(name)

    /** The push service gives each of them another address, and the app notes that. */
    fun allChange(): OwedHosts {
        each.values.forEach { it.changes() }
        return this
    }

    /** One go, in a start of the app that is killed after so many [steps]. */
    inner class Go(
        steps: Int = Int.MAX_VALUE,
        off: AndroidLets = ALL_KINDS_ON,
    ) {
        val life = Life(steps)
        val stop: CompletableJob = Job()

        /** What it says of another go, or null as long as it is not over. */
        var isWorthAnother: Boolean? = null
            private set

        init {
            val byId = each.values.withIndex().associate { (at, world) -> id(at) to world }
            val kept =
                object : NoticesOfHosts {
                    override val hosts = MutableStateFlow(byId.mapValues { it.value.disk.by(life) })

                    override suspend fun all() = hosts.value

                    override suspend fun unread() = UnreadHosts(emptySet(), emptySet())
                }
            val calls =
                CallsAtRest {
                    host,
                    to,
                    _,
                    ->
                    byId
                        .getValue(host)
                        .host
                        .by(life)
                        .pushRegister(to)
                }
            // No child of the test's: what a killed app was at never ends.
            CoroutineScope(SupervisorJob() + StandardTestDispatcher(test.testScheduler)).launch {
                isWorthAnother = TellsAddresses(kept, calls, "1") { off.off }.all(stop)
            }
            test.runCurrent()
        }
    }

    private fun id(at: Int) = HostId(ByteArray(32) { at.toByte() })
}

/** The one place of a world that is set up. */
internal val World.place: Place get() = checkNotNull(kept.place)

/** How often its host was told since it was set up. */
internal val World.timesTold: Int get() = host.told.size - 1

/** The push service gives it another address by itself, and the app notes that without a link. */
internal fun World.changes(): PushAddress {
    if (kept.place == null) setUp()
    val name = place.instance.name
    val now = google.changes(name)
    starts().hears { notesAddress(name, now) }
    check(place.hostHas == HostHas.No)
    return now
}
