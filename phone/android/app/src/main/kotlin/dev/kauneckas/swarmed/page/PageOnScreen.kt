package dev.kauneckas.swarmed.page

import android.content.Context
import dev.kauneckas.swarmed.rust.Side
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * A host's page on one screen: the WebView that it is in, the next one when that is of no use any
 * more, and how it stands. All of it is for Android's main thread.
 *
 * - **There is a WebView only once the page may be loaded,** and once there is something to load. Before
 *   the app is open WebView is not even asked whether it will do, as Android loads it to answer that.
 * - **The app's own screen stays over it until the page says that its screens are drawn,** and says
 *   why if it does not. So nobody ever looks at an empty page, and the page comes once.
 * - **A new WebView has a new page in it,** without what was typed into the last one. So there is one
 *   only when the last is of no use any more.
 * - **While another host is shown it keeps the WebView that it has,** and gets no new one: whatever
 *   ended that is of no concern before its host is shown again.
 */
internal class PageOnScreen(
    private val page: HostPage,
    private val web: Web,
    /** Whether the user has the app before them, and it is open. */
    private val inUse: Flow<Boolean>,
    time: TimeSource = TimeSource.Monotonic,
) {
    /** A WebView, and what the app knows of the page in it. */
    class InView(
        val loads: PageLoads,
        val view: HostView,
    )

    private val how = MutableStateFlow<PageStands>(PageStands.Comes)
    private val views = MutableStateFlow<InView?>(null)
    private val again = Channel<Unit>(Channel.CONFLATED)
    private val ends = Ends(time)
    private var place = Place.Behind

    val stands: StateFlow<PageStands> = how.asStateFlow()

    /** The look that the page is drawn in, once it or one before it has said that. */
    val look: StateFlow<PageLook?> get() = page.ui.look.now

    /** The WebView to be shown, or null while there is none. */
    val inView: StateFlow<InView?> = views.asStateFlow()

    /** Has it try once more, where [stands] says that the page does not come. */
    fun tryAgain() {
        page.ui.tryAgain()
        again.trySend(Unit)
    }

    /** Has the page be at this [place] on the screen from now on, in whichever WebView it is. */
    fun isAt(place: Place) {
        this.place = place
        page.isSeen = place == Place.Seen
        views.value?.view?.isAt(place)
    }

    /** Shows the page on [screen], an activity, until this is cancelled. */
    suspend fun run(screen: Context) {
        inUse.first { it }
        while (true) {
            how.value = PageStands.Comes
            val why = whyNot() ?: show(screen)
            if ((why ?: how.value) in UNSEEN) goesWithoutWhatWasLeft()
            if (why != null) {
                how.value = why
                pressed()
                ends.forget()
            }
        }
    }

    /** What the last page was given may be what kept it from being seen, so the next one gets nothing. */
    private suspend fun goesWithoutWhatWasLeft() {
        page.ui.look.forget()
        // It is the user's, who has it nowhere else: so it only is not given.
        page.ui.drafts.withholds()
    }

    /** Waits for [tryAgain]. What was pressed before is no answer to what [stands] says now. */
    private suspend fun pressed() {
        again.tryReceive()
        again.receive()
    }

    private suspend fun whyNot(): PageStands? {
        val misfit = web.misfit()
        return when {
            misfit != null -> PageStands.Unfit(misfit)
            !web.shutOff() -> PageStands.Not.NotShutOff
            else -> null
        }
    }

    /** Returns when the WebView is of no use any more: why there is to be no other, or null. */
    private suspend fun show(screen: Context): PageStands.Not? {
        combine(page.ui.opens, page.ui.latest, ::Pair).first { (opens, latest) ->
            if (!opens) how.value = latest.whyNot() ?: PageStands.Comes
            opens
        }
        do {
            // In the background Android may end each renderer as soon as it is there.
            combine(inUse, page.waits) { inUse, waits -> inUse && !waits }.first { it }
            // That is heard a moment after it was so, and another host may be shown by then.
        } while (page.waits.value)
        return page.inView {
            val loads = page.loads()
            val now = InView(loads, web.open(screen, page.profile, loads))
            views.value = now
            now.view.isAt(place)
            try {
                last(now)
            } finally {
                views.value = null
                loads.close()
                if (page.isForgotten) now.view.endsRenderer()
                now.view.close()
            }
        }
    }

    private suspend fun last(now: InView): PageStands.Not? =
        coroutineScope {
            val end = CompletableDeferred<PageStands.Not?>()
            val watching = launch { Watching(now, end).run(this) }
            end.await().also { watching.cancel() }
        }

    /** What happens to one WebView, up to its [end]. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private inner class Watching(
        private val now: InView,
        private val end: CompletableDeferred<PageStands.Not?>,
    ) {
        private val tooOld = MutableStateFlow<PageStands.Not?>(null)
        private val late = MutableStateFlow(false)

        fun run(scope: CoroutineScope) {
            scope.launch { draws() }
            scope.launch { isLate() }
            scope.launch { understands() }
            scope.launch {
                now.view.gone.first { it }
                endsWith(PageStands.Not.KeepsEnding)
            }
            scope.launch {
                now.loads.missed.first { it }
                endsWith(PageStands.Not.DrawsNothing)
            }
            scope.launch {
                now.loads.page
                    .filterNotNull()
                    .flatMapLatest { it.cutOff }
                    .first { it }
                end.complete(null)
            }
            scope.launch {
                pressed()
                end.complete(null)
            }
        }

        /**
         * Another WebView comes, unless this happened a few times in a row: then it is [often]. That
         * Android ends one that waits is as it should be, and says nothing of the page.
         */
        private fun endsWith(often: PageStands.Not) {
            end.complete(often.takeIf { !page.waits.value && ends.another() })
        }

        private suspend fun draws() =
            combine(tooOld, late, now.view.drew) { tooOld, late, drew ->
                when {
                    tooOld != null -> tooOld
                    late -> PageStands.Not.DrawsNothing
                    drew > 0 -> PageStands.Seen
                    else -> PageStands.Comes
                }
            }.collect { how.value = it }

        /**
         * A page that has all that it needs has a while to draw something. While its files are still
         * on their way it has as long as they take: the app's own screen says that they come. One that
         * waits may take for ever.
         */
        private suspend fun isLate() {
            val isWhole =
                combine(page.ui.latest, page.waits) { latest, waits ->
                    latest != Latest.Coming && !waits
                }
            combine(
                now.loads.begun,
                now.view.drew,
                page.ui.opens,
                isWhole,
                inUse,
            ) { begun, drew, opens, isWhole, inUse ->
                val isEmpty = drew == 0 || begun > drew
                begun.takeIf { isEmpty && opens && isWhole && inUse }
            }.distinctUntilChanged().collectLatest { load ->
                late.value = false
                if (load != null) {
                    delay(LONGEST)
                    late.value = true
                }
            }
        }

        /** With no number in common only another page helps, which the app has to load by itself. */
        private suspend fun understands() =
            now.loads.speaking
                .filterNotNull()
                .flatMapLatest { it.talks }
                .collectLatest { talks ->
                    tooOld.value = (talks as? Talks.Apart)?.whyNot()
                    if (talks is Talks.Apart) {
                        now.loads.page
                            .filterNotNull()
                            .flatMapLatest { it.newer }
                            .first { it != null }
                        end.complete(null)
                    }
                }
    }

    companion object {
        /** How long a page may take to draw something once all of it is on the phone. */
        val LONGEST = 15.seconds

        /** Where what a page was given may be what keeps it from being seen. */
        private val UNSEEN = setOf(PageStands.Not.DrawsNothing, PageStands.Not.KeepsEnding)
    }
}

/** The ends that came too soon, so that the app does not begin anew for ever. */
private class Ends(
    private val time: TimeSource,
) {
    private val each = ArrayDeque<kotlin.time.TimeMark>()

    /** Notes one more, and says whether that was the last one to begin anew after. */
    fun another(): Boolean {
        each.removeAll { it.elapsedNow() > WITHIN }
        each += time.markNow()
        return each.size >= MOST
    }

    fun forget() = each.clear()

    private companion object {
        const val MOST = 3
        val WITHIN = 1.minutes
    }
}

private fun Latest.whyNot(): PageStands.Not? =
    when (this) {
        Latest.Unknown, Latest.Coming, Latest.Whole -> null
        Latest.CannotShow -> PageStands.Not.NoPage
        Latest.Unsettled -> PageStands.Not.Unsettled
        Latest.NotKept -> PageStands.Not.NotKept
    }

private fun Talks.Apart.whyNot(): PageStands.Not =
    when (older) {
        Side.App -> PageStands.Not.AppTooOld
        Side.Host -> PageStands.Not.HostTooOld
    }
