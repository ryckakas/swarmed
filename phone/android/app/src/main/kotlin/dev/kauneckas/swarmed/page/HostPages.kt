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
 * and does.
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

    /** What keeps the page of the host that is shown, and its files. */
    private var keeping: Job? = null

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

    init {
        scope.launch {
            // Before any page: WebView deletes no profile that was used since the start.
            finishForgetting()
            hears()
            launch { hosts.all.collect { hears() } }
            hosts.shown.collectLatest { now ->
                // Before a page is made of a host that may have been forgotten, and paired anew since.
                hears()
                currentCoroutineContext().ensureActive()
                follow((now as? Shown.OnHost)?.takeIf { it.host.stands == Stands.Paired })
            }
        }
    }

    /** The user has read what [openedAnew] says. */
    fun knowsOpenedAnew() {
        anew.value = null
    }

    private suspend fun finishForgetting() {
        hosts.namesInUse()?.let { files.keepOnly(it) }
        files.oldDraftsGo()
        val left = hosts.profilesLeft.names()
        // WebView takes a while to load, and only this would load it here.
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
        scope.launch {
            last?.isClosed()
            web.empty(host.profile)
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
        return same ?: HostPage(now, files.of(now.host), bridge, ownScreen, ::tries)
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
