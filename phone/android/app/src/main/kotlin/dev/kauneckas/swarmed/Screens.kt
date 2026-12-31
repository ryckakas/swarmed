package dev.kauneckas.swarmed

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.list.ListScreens
import dev.kauneckas.swarmed.lock.LockOnScreen
import dev.kauneckas.swarmed.lock.LockScreen
import dev.kauneckas.swarmed.lock.LockStands
import dev.kauneckas.swarmed.page.HostPage
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.pairing.Pairer
import dev.kauneckas.swarmed.pairing.PairingScreen
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.share.BelowShareLine
import dev.kauneckas.swarmed.share.ShareScreen
import dev.kauneckas.swarmed.share.ShareShows
import dev.kauneckas.swarmed.share.shows
import dev.kauneckas.swarmed.share.whyNotPlaced

/**
 * Whatever there is to see now: a host's page, with what the app has above it ([AbovePage]), or a
 * screen of the app's own. The page is beneath whichever screen there is, so that it can draw while the
 * user still sees that, and stays as it is while the user is elsewhere in the app. Beneath it is the
 * page of the host before it, if there is one ([HostPages]).
 * [Sight][dev.kauneckas.swarmed.page.Sight] says whose turn it is, and nobody sees the page while they
 * pair the phone.
 *
 * While the app is locked there is no screen of its own: nothing that Back or TalkBack could reach. The
 * pages stay where they are, and [lock] has nobody see them.
 */
@Composable
internal fun Screens(
    app: SwarmedApp,
    lock: LockOnScreen,
) {
    val running by app.running.collectAsState()
    val ready = running
    val pages = ready?.let { rememberPages(app, it.pages) } ?: PagesHere()
    val behind = pages.shown?.behind() ?: PageBehind()
    val isPairing = ready?.let { isPairing(it.pairer) } ?: false
    // What the app has to say or to ask about a share comes over the page, and after a pairing.
    val share = app.shares.shows()?.takeIf { !isPairing }
    val isPage =
        behind.stands == PageStands.Seen && behind.sight.isPage && !isPairing && share == null
    val isSeen = isPage && lock.isOpen
    val around = colourAround(pages.shown?.view, isSeen)
    Box {
        Pages(pages, isSeen, around) {
            if (ready != null) AbovePage(ready, app.shares, pages.shown?.page, around, isSeen)
        }
        if (!isPage && lock.isOpen) OwnScreen(app, ready, behind, share)
    }
    lock.GoesOnceTheyAreDrawn()
}

/** The one of the app's own screens that there is to see now. */
@Composable
private fun OwnScreen(
    app: SwarmedApp,
    running: Running?,
    page: PageBehind,
    share: ShareShows?,
) {
    val rust by app.rust.collectAsState()
    Frame(app.version, rust) {
        when {
            running != null -> RunningScreen(app, running, page, share)
            rust is Loaded.Failed -> FailedScreen()
            else -> OpeningScreen()
        }
    }
}

/** What there is to see while the app is locked, and [stands] as this says. It names no host. */
@Composable
internal fun LockedScreen(
    app: SwarmedApp,
    stands: LockStands,
) {
    val rust by app.rust.collectAsState()
    Frame(app.version, rust) {
        when (stands) {
            is LockStands.Asking -> LockScreen(stands.says, app.lock::unlock)

            // It is known in a moment whether the app has to ask, and looks as if it began.
            is LockStands.Looking, is LockStands.Open -> OpeningScreen()
        }
    }
}

/** A host's page, and what shows it on this screen. */
private class PageHere(
    val page: HostPage,
    val view: PageOnScreen,
)

/** All pages that there are, and the one of the host that the app shows, or null without one. */
private class PagesHere(
    val all: List<PageHere> = emptyList(),
    val shown: PageHere? = null,
)

@Composable
private fun rememberPages(
    app: SwarmedApp,
    pages: HostPages,
): PagesHere {
    val alive by pages.alive.collectAsState()
    val all =
        alive.all.map {
            key(it) { remember { PageHere(it, PageOnScreen(it, app.web, app.lock.inUse)) } }
        }
    return PagesHere(all, all.find { it.page === alive.shown })
}

/** Each page that is to be loaded, all in the same room, and the one that is shown over the other. */
@Composable
private fun Pages(
    pages: PagesHere,
    isSeen: Boolean,
    around: Color,
    above: @Composable () -> Unit,
) {
    val loaded =
        pages.all.filter {
            key(it) {
                it.page.sight
                    .collectAsState()
                    .value.isLoaded
            }
        }
    if (loaded.isEmpty()) return
    PageFrame(around, above) {
        for (page in loaded) {
            val place =
                when {
                    page !== pages.shown -> Place.Waits
                    isSeen -> Place.Seen
                    else -> Place.Behind
                }
            key(page) { HostPageScreen(page.view, place, around) }
        }
    }
}

/** How things stand with this page. What was known of another counts for nothing. */
@Composable
private fun PageHere.behind(): PageBehind =
    key(this) {
        val sight by page.sight.collectAsState()
        val stands by view.stands.collectAsState()
        val inView by view.inView.collectAsState()
        val calls =
            inView?.let {
                key(it) {
                    it.loads.speaking
                        .collectAsState()
                        .value
                }
            }
        val newer = calls?.let { key(it) { it.newer.collectAsState().value } }
        val knowsShares by page.share.knows.collectAsState()
        PageBehind(sight, stands, page.id, newer.orEmpty(), knowsShares, view::tryAgain)
    }

@Composable
private fun isPairing(pairer: Pairer): Boolean = pairer.step.collectAsState().value != null

@Composable
private fun RunningScreen(
    app: SwarmedApp,
    running: Running,
    page: PageBehind,
    share: ShareShows?,
) {
    val pairer = running.pairer
    val shown by running.hosts.shown.collectAsState()
    val step by pairer.step.collectAsState()
    val opening by pairer.opening.collectAsState()
    // Without a pairing Back leaves the app, as it does in any other, or leads to the host's page.
    BackHandler(enabled = step != null || opening, onBack = pairer::back)

    val pairing = step
    when {
        pairing != null -> {
            PairingScreen(pairing, pairer, running.list)
        }

        share != null -> {
            ShareScreen(share, app.shares, shown.whyNotPlaced(page.knowsShares))
        }

        else -> {
            BelowShareLine(app.shares) { HostsScreen(app, running, page) }
        }
    }
}

@Composable
private fun HostsScreen(
    app: SwarmedApp,
    running: Running,
    page: PageBehind,
) {
    val hosts = running.hosts
    val pairer = running.pairer
    val shown by hosts.shown.collectAsState()
    val network by app.watch.network.collectAsState()
    val isOpen by running.pages.ownScreen.isOpen
        .collectAsState()
    // The page hears of that by itself, and nothing says in which order. So the list stays until it has,
    // and the host's own screen cannot come up between the two.
    val isListOpen = isOpen || page.sight.leadsBack
    val mayList = hosts.removed.mayList()
    val presses = Presses(hosts::tryAgain, pairer::start, running.list::open)
    when (val now = shown) {
        is Shown.Loading -> {
            OpeningScreen()
        }

        is Shown.Nobody -> {
            PairingScreen(Step.Start, pairer, running.list)
        }

        is Shown.OnHost -> {
            if (isListOpen) {
                ListScreens(running, now, network, page)
            } else {
                HostScreen(now, network, page, mayList, presses)
            }
        }

        is Shown.KeyUnreadable -> {
            if (isListOpen) {
                ListScreens(running, now, network, page)
            } else {
                KeyUnreadableScreen(now, mayList, presses)
            }
        }
    }
}

@Composable
private fun OpeningScreen() {
    Page(heading = stringResource(R.string.opening_heading), picture = { WorkingPicture() })
}

@Composable
private fun FailedScreen() {
    Page(
        heading = stringResource(R.string.failed_heading),
        picture = decoration { EndedPicture() },
    ) {
        Body(stringResource(R.string.failed_body))
    }
}
