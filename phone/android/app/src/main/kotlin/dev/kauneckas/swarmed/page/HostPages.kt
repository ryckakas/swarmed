package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlin.time.Duration.Companion.seconds

/**
 * The page of the host that the app shows, the one of the host before it, and what keeps the files of
 * the shown one as new as the host's.
 *
 * There is one in the app, for as long as it runs: how things stand is no screen's, which may come
 * and go.
 *
 * **One page waits at most.** Each holds the memory of a whole browser page, and going back and forth
 * between two hosts is what people do. So a third host takes the place of the one that was shown
 * longest ago.
 *
 * **What a forgotten host's page left on the phone goes here,** whichever host is shown: at once its
 * files and what it kept in WebView, and at the next start the profile that this was in. By then its
 * key is gone already (`KeptHosts`), and what is not done when the app is killed the next start finds
 * and does. A host may be forgotten by a push too, in an app that nobody has opened since its start. Then
 * the files alone go at once, as nothing here loads WebView for that, and the profile once the app is
 * opened: no page of this start was ever in it.
 *
 * **There is no page before the user has the app before them.** Android also starts the app for a push or
 * a job, without any screen. Neither a page nor WebView is of any use then, and both take time and memory.
 *
 * **While the app is locked there is the page's object at most,** with what the phone has kept for it.
 * Made only as the app opens, it would have to wait for the first picture of that, and the user for the
 * page. It is in no WebView, and has nothing from its host, before the app is open ([PageOnScreen]).
 */
class HostPages(
    private val hosts: Hosts,
    private val files: PageFiles,
    private val web: Web,
    private val bridge: Bridge,
    private val watch: Watch,
    /** On Android's main thread. */
    private val scope: CoroutineScope,
) {
    /** The pages that there are. [HostPage.sight] says whether [shown] is to be seen. */
    class Alive(
        /** Of the host that the app shows, or null without one that the phone is paired with. */
        val shown: HostPage? = null,
        /**
         * That one, and the one that waits. They are in the order in which they were made, which stays
         * as another is shown: a WebView that is moved on the screen is taken out of it for a moment.
         */
        val all: List<HostPage> = emptyList(),
    )

    private val pages = MutableStateFlow(Alive())
    private val anew = MutableStateFlow<HostId?>(null)
    private val trying = Mutex()
    private val hearing = Mutex()

    /** The hosts that the phone was paired with when that was looked at last. */
    private var paired = emptyMap<HostId, KnownHost>()

    /** Pages that another took the place of, whose hosts were not shown since. */
    private val dropped = mutableMapOf<HostId, HostPage>()

    private val said = MutableStateFlow<StillWaits?>(null)

    /** A [session] that the user wants to see, until the page of its [host] is the one that is shown. */
    private class Wish(
        val host: HostId,
        val session: Long,
    )

    private var wish: Wish? = null

    /** What the pages have followed to. [Hosts.shown] is ahead of it for a moment. */
    private var followed: Shown = Shown.Loading

    /** What keeps the page of the host that is shown, and its files. */
    private var keeping: Job? = null

    /** Whether the app was open since its start. Before that WebView is not loaded. */
    private var wasInUse = false

    /** Whether the app's own screen is open over whichever page there is. */
    val ownScreen = OwnScreen()

    val alive: StateFlow<Alive> = pages.asStateFlow()

    /**
     * The host that is shown, if its page was opened anew since the user left it and what they may have
     * typed there is gone with that, or else null. That is so only of a page that did not have the app
     * keep it ([HostPage.losesText]), as that of an older host. It is said once, until [knowsOpenedAnew]
     * or until another host is shown, and never of what was there before the app was started.
     */
    val openedAnew: StateFlow<HostId?> = anew.asStateFlow()

    /** Which sessions still wait, each time that the page of the host that is shown says so. */
    val waits: StateFlow<StillWaits?> = said.asStateFlow()

    /** What each start of the app does before anything else, also one without a screen. */
    private val started =
        scope.launch {
            hosts.shown.first { it !is Shown.Loading }
            // First, so that a host that is forgotten while the files are looked at is not missed.
            hears()
            hosts.namesInUse()?.let { files.keepOnly(it) }
            files.oldDraftsGo()
        }

    init {
        scope.launch {
            started.join()
            launch { hosts.all.collect { hears() } }
            val opens =
                launch {
                    watch.inUse.first { it }
                    wasInUse = true
                    profilesOfForgottenGo()
                }
            watch.isInFront.first { it }
            // Those from before this start go before any page. Of a host that is forgotten after this,
            // behind the lock, the profile goes beside the page of another, which does not wait for it.
            if (hosts.profilesLeft.names().isNotEmpty()) opens.join()
            hosts.shown.collectLatest { now ->
                // Before a page is made of a host that may have been forgotten, and paired anew since.
                hears()
                currentCoroutineContext().ensureActive()
                followed = now
                follow((now as? Shown.OnHost)?.takeIf { it.host.stands == Stands.Paired })
            }
        }
    }

    /** The user has read what [openedAnew] says. */
    fun knowsOpenedAnew() {
        anew.value = null
    }

    /**
     * Has the files be gone of every host that the phone has forgotten by now, and waits for that. If a
     * page of one is there, it has ended by then. Once begun this goes on to its end, whoever waits.
     */
    suspend fun forgottenGo() =
        withContext(scope.coroutineContext + NonCancellable) {
            started.join()
            hears()
        }

    /**
     * Has the page of this [host] show one of its sessions, for a user who comes from its notice, and
     * closes the app's own screen. To be called right after [Hosts.show], on Android's main thread.
     *
     * The page hears of it once it lives, however long that takes. Another host that is shown before
     * then takes its place, and so does another session. It does nothing if this host is not shown.
     */
    fun opens(
        host: HostId,
        session: Long,
    ) {
        wish = Wish(host, session)
        leadsToWish()
    }

    /** Not before the pages have followed: the user would see the page of the host before this one. */
    private fun leadsToWish() {
        val wants = wish
        if (wants == null || followed !== hosts.shown.value) return
        wish = null
        if (followed.hostId() != wants.host) return
        pages.value.shown
            ?.notices
            ?.opens(wants.session)
        ownScreen.closes()
    }

    /** Asks WebView only if there are any, since that loads it. */
    private suspend fun profilesOfForgottenGo() {
        val left = hosts.profilesLeft.names()
        if (left.isNotEmpty()) hosts.profilesLeft.areGone(web.delete(left))
    }

    /** Looks at what became of the hosts since the last time. Once begun it goes on to its end. */
    private suspend fun hears() =
        withContext(NonCancellable) {
            hearing.withLock {
                val before = paired
                paired =
                    hosts.all.value
                        .filter { it.stands == Stands.Paired }
                        .associateBy { it.id }
                // Whoever has just paired is done with the app's own screen.
                if (paired.values.any { it.pairing != before[it.id]?.pairing }) ownScreen.closes()
                // One that was paired anew meanwhile was forgotten too, which another profile shows.
                before.values.filter { paired[it.id]?.profile != it.profile }.forEach { forget(it) }
            }
        }

    private suspend fun forget(host: KnownHost) {
        val last = pages.value.all.find { it.id == host.id } ?: dropped[host.id]
        val shown = pages.value.shown
        // Before its screen hears of it, which closes the page by this.
        last?.endsForGood()
        pages.value = Alive(shown.takeIf { it !== last }, pages.value.all.filter { it !== last })
        dropped -= host.id
        if (anew.value == host.id) anew.value = null
        // It can be shown still, as [Hosts.all] is ahead. What is being fetched would be written again.
        if (last === shown) keeping?.cancelAndJoin()
        files.forget(host.id)
        // A page that is still open would keep something again. Its screen closes it, which may take
        // until the user has the app before them. Nothing here waits for that.
        if (wasInUse) {
            scope.launch {
                last?.isClosed()
                web.empty(host.profile)
            }
        }
    }

    private suspend fun follow(now: Shown.OnHost?) {
        val page = now?.let(::pageOf)
        val before = pages.value
        val others = before.all.filter { it !== page }
        others.forEach(HostPage::goesAway)
        // The one that was shown until now, or the one that goes on to wait.
        val waits = before.shown.takeIf { it in others } ?: others.lastOrNull()
        others.filter { it !== waits }.forEach { dropped[it.id] = it }
        val all = before.all.filter { it === page || it === waits }
        pages.value = Alive(page, if (page == null || page in all) all else all + page)
        if (now == null) anew.value = null
        leadsToWish()
        if (now != null && page != null) keeps(page, now)
    }

    private fun pageOf(now: Shown.OnHost): HostPage {
        val id = now.host.id
        val before = pages.value
        val same = before.all.find { it.id == id }
        if (id != before.shown?.id) {
            val isAnew = dropped.remove(id)?.losesText ?: same?.hasLostText ?: false
            anew.value = id.takeIf { isAnew }
        }
        same?.isNow(now)
        val itsFiles = files.of(now.host)
        return same ?: HostPage(now, itsFiles, bridge, ownScreen, ::tries) { said.value = it }
    }

    /** Keeps the [page] of the host that is shown as this stands, until it is cancelled. */
    private suspend fun keeps(
        page: HostPage,
        now: Shown.OnHost,
    ) = coroutineScope {
        keeping =
            launch {
                launch {
                    page.ui.follow(now.link) { path, atMost ->
                        now.asks.ask(Request.file(path).atMost(atMost))
                    }
                }
                page.looks(now.link, watch)
            }
    }

    /**
     * Tries as the button on the app's own screen does: one at a time, each for a moment at least. So a
     * page that says it again and again has the app try no more often than a user could.
     */
    private fun tries() {
        scope.launch {
            if (!trying.tryLock()) return@launch
            try {
                hosts.tryAgain()
                delay(A_MOMENT)
            } finally {
                trying.unlock()
            }
        }
    }

    private companion object {
        val A_MOMENT = 1.seconds
    }
}

private fun Shown.hostId(): HostId? =
    when (this) {
        is Shown.Loading, is Shown.Nobody -> null
        is Shown.OnHost -> host.id
        is Shown.KeyUnreadable -> host.id
    }
