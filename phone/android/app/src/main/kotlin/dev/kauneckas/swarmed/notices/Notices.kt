package dev.kauneckas.swarmed.notices

import android.provider.Settings
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The notices of all hosts, for as long as the app runs, with a screen or without. It brings together
 * what each part goes by, and has no rule of its own:
 *
 * - [Registering] has a host send them, and [KeptNotices] is what is kept of that.
 * - [HearsPushes] takes what comes, and [ShowsNotices] has it be on the screen.
 * - [LeadsToSession] goes where a pressed one leads.
 */
class Notices internal constructor(
    private val app: SwarmedApp,
    private val hosts: Hosts,
    private val pages: HostPages,
    rust: Rust,
    private val beside: CoroutineDispatcher,
    /** On Android's main thread, for as long as the app runs. */
    private val scope: CoroutineScope,
) {
    private val tray = Tray(app)
    private val lets = MutableStateFlow(tray.lets())
    private val inUse = app.lock.inUse
    private val onPage = PageList(hosts.shown, pages.waits, inUse, scope)
    private val shows = ShowsNotices(hosts, tray, onPage::of, ::start, beside)
    private val addresses = LibraryAddresses({ app.pushes }, beside)
    private val registering =
        AllRegistering(hosts.notices, lets, CoroutineScope(SupervisorJob() + beside)) { disk ->
            DoesSteps(addresses, disk, app.version)
        }

    internal val hears =
        HearsPushes(
            kept = hosts.notices,
            addresses = addresses,
            reads = rust::pushed,
            shows = shows,
            follows = HearsPushes.Follows(pages::forgottenGo) { AddressJob.isDue(app) },
            beside = beside,
        )

    init {
        val atStart = lets.value
        scope.launch {
            // First, since it takes away what is of none of the hosts there are now.
            leftoversGo()
            launch { registering.follows(hosts.shown) }
            launch { on().collect { shows.othersGo() } }
            launch { lets.dropWhile { it == atStart }.collect { shows.letsChanged() } }
            launch { inUse.collect { if (it) looksAnew() } }
            launch { onPage.now.filterNotNull().collectLatest { held(it.host, it.sessions) } }
            launch { seen().filterNotNull().collect(shows::isSeen) }
            LeadsToSession(hosts, pages, inUse).follows(app.pressed)
        }
    }

    /** How the notices of this [host] stand, for its screen. */
    @OptIn(ExperimentalCoroutinesApi::class)
    internal fun stand(host: HostId): Flow<NoticesStand> =
        registering.now
            .map { it[host] }
            .distinctUntilChanged()
            .flatMapLatest { it?.stands ?: emptyFlow() }

    /** What [stand] begins with, or null for a host that the phone is not paired with. */
    internal fun standsNow(host: HostId): NoticesStand? = registering.now.value[host]?.standsNow

    /** The user turned the switch of this [host]. It says whether that is kept. */
    internal suspend fun turns(
        host: HostId,
        isOn: Boolean,
    ): Boolean = registering.now.value[host]?.turns(isOn) == true

    /** Has the [host] send a sample, and says what came of it. */
    internal suspend fun tries(host: HostId): SampleCame =
        registering.now.value[host]?.tries() ?: SampleCame.NotAsked

    /** The user may have changed in Android's settings what the app may show. */
    internal suspend fun looksAnew() {
        lets.value = withContext(beside) { tray.lets() }
    }

    /**
     * What the push library kept of hosts of which it was told, just before the app was killed. While a
     * host's file could not be read nobody knows which key is its own, and so none goes.
     */
    private suspend fun leftoversGo() {
        if (!hosts.notices.unread().isNone) return
        val kept =
            hosts.notices
                .all()
                .values
                .map { it.now.value }
        val instances = kept.flatMap { it.left + listOfNotNull(it.place?.instance) }
        withContext(beside) { app.pushes.keepsOnly(instances.map { it.signer }.toSet()) }
    }

    private suspend fun held(
        host: HostId,
        sessions: Set<Long>,
    ) {
        hosts.notices.hosts.value[host]
            ?.let { shows.heldTo(host, it, sessions) }
    }

    /**
     * The hosts whose notices are on, and whether the user was told of anything there. That begins anew
     * where one is paired anew.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun on(): Flow<Map<HostId, Boolean>> =
        hosts.notices.hosts
            .flatMapLatest(::onAmong)
            .distinctUntilChanged()

    private fun onAmong(all: Map<HostId, NoticesDisk>): Flow<Map<HostId, Boolean>> {
        val each =
            all.map { (id, disk) ->
                disk.now.map { kept -> (id to (kept.told.number != null)).takeIf { kept.isOn } }
            }
        return if (each.isEmpty()) {
            flowOf(emptyMap())
        } else {
            combine(each) { it.filterNotNull().toMap() }
        }
    }

    /** The host that the user has before them, or null. */
    private fun seen(): Flow<HostId?> =
        combine(hosts.shown, inUse) { shown, isInUse ->
            (shown as? Shown.OnHost)?.host?.id?.takeIf { isInUse }
        }.distinctUntilChanged()

    /** Another after each restart of the phone, which takes all notices from the screen. */
    private fun start(): Long =
        Settings.Global.getInt(app.contentResolver, Settings.Global.BOOT_COUNT, 0).toLong()
}
