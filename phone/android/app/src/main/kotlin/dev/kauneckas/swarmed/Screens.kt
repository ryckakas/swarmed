package dev.kauneckas.swarmed

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.pairing.Pairer
import dev.kauneckas.swarmed.pairing.PairingScreen
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Loaded

/**
 * Whatever there is to see now: a host's page, or a screen of the app's own. While a page comes the
 * two lie over each other, so that the page can draw while the user still sees the screen.
 */
@Composable
internal fun Screens(app: SwarmedApp) {
    val rust by app.rust.collectAsState()
    val running by app.running.collectAsState()
    val ready = running
    val page = ready?.let { rememberPageOnScreen(app, it) }
    val stands = page?.stands?.collectAsState()?.value
    val isSeen = stands == PageStands.Seen
    val around = colourAround(page, isSeen)
    Box {
        if (page != null) PageFrame(around) { HostPageScreen(page, isSeen, around) }
        if (!isSeen) {
            Frame(app.version, rust) {
                when {
                    ready != null -> RunningScreen(ready.hosts, ready.pairer, page, stands)
                    rust is Loaded.Failed -> FailedScreen()
                    else -> OpeningScreen()
                }
            }
        }
    }
}

/** The page to be shown or to come, or null while there is only the app's own to see. */
@Composable
private fun rememberPageOnScreen(
    app: SwarmedApp,
    running: Running,
): PageOnScreen? {
    val step by running.pairer.step.collectAsState()
    val page by running.pages.shown.collectAsState()
    val shown = page?.takeIf { step == null } ?: return null
    return remember(shown) { PageOnScreen(shown, app.web, app.inFront) }
}

@Composable
private fun RunningScreen(
    hosts: Hosts,
    pairer: Pairer,
    page: PageOnScreen?,
    stands: PageStands?,
) {
    val step by pairer.step.collectAsState()
    val opening by pairer.opening.collectAsState()
    // Without a pairing Back leaves the app, as it does in any other.
    BackHandler(enabled = step != null || opening, onBack = pairer::back)

    when (val pairing = step) {
        null -> HostsScreen(hosts, pairer, page, stands)
        else -> PairingScreen(pairing, pairer)
    }
}

@Composable
private fun HostsScreen(
    hosts: Hosts,
    pairer: Pairer,
    page: PageOnScreen?,
    stands: PageStands?,
) {
    val shown by hosts.shown.collectAsState()
    when (val now = shown) {
        is Shown.Loading -> {
            OpeningScreen()
        }

        is Shown.Nobody -> {
            PairingScreen(Step.Start, pairer)
        }

        is Shown.OnHost -> {
            HostScreen(now, hosts::tryAgain, pairer::start, stands) { page?.tryAgain() }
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
