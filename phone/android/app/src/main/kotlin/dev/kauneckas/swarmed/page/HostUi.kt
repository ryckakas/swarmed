package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.time.Duration.Companion.seconds

/**
 * The UI of one host, as the phone keeps it: fetched while there is a link, and there at once the
 * next time, also without one.
 *
 * - **No page gets files of two versions** before it loads itself again: see [PageLoads]. [open]
 *   binds it to one for its life.
 * - **A new page gets the newest whole version,** which is the one that the host was last known to
 *   have. Only while there is no whole one at all does it get the version that is being fetched, each
 *   file as it arrives.
 * - **A version stays as long as a page uses it.** Beside those there are only the newest whole one
 *   and the one that is being fetched.
 * - **The user's [look] and [drafts] lie beside the versions,** for whichever of them the next page is
 *   of.
 */
class HostUi internal constructor(
    /** Where the versions are. */
    folder: File,
    private val disk: CoroutineDispatcher,
    kept: DraftsFile,
    /** The time, in milliseconds since 1970. */
    clock: () -> Long,
) {
    /** Something says that another try is worth it. */
    private val wakes = Channel<Unit>(Channel.CONFLATED)
    private val scope = CoroutineScope(SupervisorJob() + disk)
    private val versions = UiVersions(folder, scope, lacking = ::tryAgain)

    /** What the pages of this host are drawn in before they have heard of it. */
    internal val look = KeptLook(File(folder, "look"), scope)

    /** What was typed on them and not sent. */
    internal val drafts = KeptDrafts(DraftsDisk(kept, scope), scope, clock)
    private val loaded =
        scope.launch {
            // First, since a page may open as soon as there are versions.
            look.load()
            drafts.load()
            versions.load()
        }

    /** Held for as long as a link is followed. */
    private val following = Mutex()
    private val stands = MutableStateFlow(Latest.Unknown)

    /** Tries in a row that did not settle, whichever versions they were for. */
    private var unsettled = 0

    /** Whether [open] gives a page now. If not, [latest] says why. */
    val opens: StateFlow<Boolean> = versions.opens

    /** How far the phone is with the version that the host has now. */
    val latest: StateFlow<Latest> = stands.asStateFlow()

    /** A page that is about to be loaded, or null if there is nothing to load it from. */
    fun open(): OpenPage? = versions.open()

    /**
     * Keeps the UI as new as the host's for as long as this runs, by [link], which says how the link
     * to the host stands, and [host], which asks over it. It does not return by itself while [link]
     * goes on. One of these runs at a time: another waits until the one before is cancelled.
     */
    suspend fun follow(
        link: Flow<Standing?>,
        host: AsksHost,
    ) = withContext(disk) {
        following.withLock {
            loaded.join()
            try {
                link
                    .map { (it as? Standing.Up)?.welcome }
                    .distinctUntilChanged()
                    .collectLatest { if (it == null) unlinked() else keepUp(it.ui, host) }
            } finally {
                unlinked()
            }
        }
    }

    /** Tries once more after [latest] said that the app has stopped: for a press of the user's. */
    fun tryAgain() {
        wakes.trySend(Unit)
    }

    /**
     * The app has this host no more, and its folder is about to be deleted. Nothing in here may touch
     * that any more: the same host may be paired anew, with a UI of its own there. A page that is still
     * open may say something yet, such as its [look] or what is typed there. It may wait for the disk.
     */
    internal fun letGo() {
        scope.cancel()
        look.letGo()
        drafts.letGo()
    }

    private fun unlinked() {
        versions.unnamed()
        stands.value = Latest.Unknown
    }

    /** Has the version [ui], which the host says it has, and goes on until it is cancelled. */
    private suspend fun keepUp(
        ui: String?,
        host: AsksHost,
    ) {
        val fingerprint = Fingerprint.read(ui)
        if (fingerprint == null) {
            versions.unnamed(hasNone = true)
            stands.value = Latest.CannotShow
            awaitCancellation()
        }
        val version = versions.name(fingerprint)
        while (true) {
            fetch(version, host)
            stands.value = Latest.Whole
            wakes.receive()
        }
    }

    /** Returns once the version is whole. */
    private suspend fun fetch(
        version: UiVersion,
        host: AsksHost,
    ) {
        var pause = PAUSE
        while (version.number == null) {
            stands.value = Latest.Coming
            val came = Fetching(version, host, versions::settled).run()
            val why = stopsBy(version, came)
            if (why != null) {
                stop(version, why)
            } else if (came != Came.All) {
                delay(pause)
                pause = minOf(pause * 2, LONGEST_PAUSE)
            }
        }
        unsettled = 0
    }

    /** Why the app stops after a try that ended as [came], or null if it does not. */
    private suspend fun stopsBy(
        version: UiVersion,
        came: Came,
    ): Latest? =
        when (came) {
            Came.All -> Latest.NotKept.takeUnless { versions.becomesNewest(version) }
            Came.Lost -> null
            Came.Unsettled -> Latest.Unsettled.takeIf { ++unsettled == TRIES }
            Came.TooLarge -> Latest.CannotShow.takeIf { ++unsettled == TRIES }
            Came.NoPage -> Latest.CannotShow
            Came.NotKept -> Latest.NotKept
        }

    /** Does nothing until something says that another try is worth it. The next link does so too. */
    private suspend fun stop(
        version: UiVersion,
        why: Latest,
    ) {
        unsettled = 0
        // What was pressed before is no answer to this.
        wakes.tryReceive()
        versions.stop(version, stopped = true)
        stands.value = why
        wakes.receive()
        versions.stop(version, stopped = false)
    }

    private companion object {
        /** After so many tries in a row that did not settle, no other is likely to. */
        const val TRIES = 3

        /** Between two tries, twice as long after each, and never longer than the other. */
        val PAUSE = 1.seconds
        val LONGEST_PAUSE = 30.seconds
    }
}

/** How far the phone is with the version of its UI that a host has now. */
enum class Latest {
    /** There is no link, so nobody knows what the host has. */
    Unknown,

    /** It is being fetched. */
    Coming,

    /** All of it is here. */
    Whole,

    /**
     * It cannot be shown: the host has no UI, no list of its files, or files that are too large.
     * Another Swarmed on the host mends that.
     */
    CannotShow,

    /**
     * What the host sends does not fit together, three times in a row. The app has stopped until the
     * next link or [HostUi.tryAgain].
     */
    Unsettled,

    /**
     * The phone could not write it, as with a full disk. The app has stopped until the next link or
     * [HostUi.tryAgain].
     */
    NotKept,
}
