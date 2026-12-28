package dev.kauneckas.swarmed

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.HostPage
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.pairing.Pairer
import dev.kauneckas.swarmed.pairing.PairingScreen
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Loaded

/**
 * Whatever there is to see now: a host's page, or a screen of the app's own. The page is beneath
 * whichever screen there is, so that it can draw while the user still sees that, and stays as it is
 * while the user is elsewhere in the app. [Sight][dev.kauneckas.swarmed.page.Sight] says whose turn it
 * is, and nobody sees the page while they pair the phone.
 */
@Composable
internal fun Screens(app: SwarmedApp) {
    val rust by app.rust.collectAsState()
    val running by app.running.collectAsState()
    val ready = running
    val page = ready?.let { rememberPageOnScreen(app, it) }
    val behind = page?.behind() ?: PageBehind()
    val isPairing = ready?.let { isPairing(it.pairer) } ?: false
    val isSeen = behind.stands == PageStands.Seen && behind.sight.isPage && !isPairing
    val around = colourAround(page?.view, isSeen)
    Box {
        if (page != null && behind.sight.isLoaded) {
            PageFrame(around) { key(page) { HostPageScreen(page.view, isSeen, around) } }
        }
        if (!isSeen) {
            Frame(app.version, rust) {
                when {
                    ready != null -> RunningScreen(app, ready, behind)
                    rust is Loaded.Failed -> FailedScreen()
                    else -> OpeningScreen()
                }
            }
        }
    }
}

/** A host's page, and what shows it on this screen. */
private class PageHere(
    val page: HostPage,
    val view: PageOnScreen,
)

/** The page of the host that the app shows, or null while there is only the app's own to see. */
@Composable
private fun rememberPageOnScreen(
    app: SwarmedApp,
    running: Running,
): PageHere? {
    val page by running.pages.shown.collectAsState()
    return page?.let { remember(it) { PageHere(it, PageOnScreen(it, app.web, app.inFront)) } }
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
        PageBehind(sight, stands, newer.orEmpty(), view::tryAgain, page::goBack)
    }

@Composable
private fun isPairing(pairer: Pairer): Boolean = pairer.step.collectAsState().value != null

@Composable
private fun RunningScreen(
    app: SwarmedApp,
    running: Running,
    page: PageBehind,
) {
    val pairer = running.pairer
    val step by pairer.step.collectAsState()
    val opening by pairer.opening.collectAsState()
    // Without a pairing Back leaves the app, as it does in any other, or leads to the host's page.
    BackHandler(enabled = step != null || opening, onBack = pairer::back)

    when (val pairing = step) {
        null -> HostsScreen(app, running, page)
        else -> PairingScreen(pairing, pairer)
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
    when (val now = shown) {
        is Shown.Loading -> {
            OpeningScreen()
        }

        is Shown.Nobody -> {
            PairingScreen(Step.Start, pairer)
        }

        is Shown.OnHost -> {
            val network by app.watch.network.collectAsState()
            HostScreen(now, network, page, hosts::tryAgain, pairer::start)
        }

        is Shown.KeyUnreadable -> {
            KeyUnreadableScreen(now, hosts::tryAgain, pairer::start)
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
