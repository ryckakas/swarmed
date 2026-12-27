package dev.kauneckas.swarmed

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.pairing.Pairer
import dev.kauneckas.swarmed.pairing.PairingScreen
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.rust.Loaded

/** Whatever there is to see now, over the versions, which stay in their place through all of it. */
@Composable
internal fun Screens(app: SwarmedApp) {
    val rust by app.rust.collectAsState()
    val running by app.running.collectAsState()
    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(modifier = Modifier.safeDrawingPadding()) {
            Box(modifier = Modifier.weight(1f)) {
                val ready = running
                when {
                    ready != null -> RunningScreen(ready.hosts, ready.pairer)
                    rust is Loaded.Failed -> FailedScreen()
                    else -> OpeningScreen()
                }
            }
            Versions(
                appVersion = app.version,
                rust = rust,
                modifier =
                    Modifier.fillMaxWidth().padding(horizontal = PAGE_SIDE, vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun RunningScreen(
    hosts: Hosts,
    pairer: Pairer,
) {
    val step by pairer.step.collectAsState()
    val opening by pairer.opening.collectAsState()
    // Without a pairing Back leaves the app, as it does in any other.
    BackHandler(enabled = step != null || opening, onBack = pairer::back)

    when (val pairing = step) {
        null -> HostsScreen(hosts, pairer)
        else -> PairingScreen(pairing, pairer)
    }
}

@Composable
private fun HostsScreen(
    hosts: Hosts,
    pairer: Pairer,
) {
    val shown by hosts.shown.collectAsState()
    when (val now = shown) {
        is Shown.Loading -> OpeningScreen()
        is Shown.Nobody -> PairingScreen(Step.Start, pairer)
        is Shown.OnHost -> HostScreen(now, pairer::start)
        is Shown.KeyUnreadable -> KeyUnreadableScreen(now, hosts::tryKeyAgain, pairer::start)
    }
}

@Composable
private fun OpeningScreen() {
    Page(heading = stringResource(R.string.opening_heading), picture = { WorkingPicture() })
}

@Composable
private fun FailedScreen() {
    Page(heading = stringResource(R.string.failed_heading), picture = { EndedPicture() }) {
        Body(stringResource(R.string.failed_body))
    }
}
