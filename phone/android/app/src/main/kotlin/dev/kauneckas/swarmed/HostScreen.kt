package dev.kauneckas.swarmed

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.PageStands
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * The host that the phone is paired with, and how the link to it stands. Once a [page] of the host's
 * comes this stays over it until it has drawn something, and says why if it does not come.
 * [onTryPage] tries that once more.
 */
@Composable
internal fun HostScreen(
    shown: Shown.OnHost,
    onTry: suspend () -> Unit,
    onPair: () -> Unit,
    page: PageStands? = null,
    onTryPage: () -> Unit = {},
) {
    val standing by shown.link.collectAsState()
    val ofPage = page.words(standing)
    val link = ofPage ?: standing.words()
    val tries = rememberTries(onTry)
    val tryAgain = if (ofPage != null) onTryPage else tries::start
    Page(
        heading = shownHostName(shown.host.name),
        picture = { HostPicture(shown.host.colour, works = link.works || tries.goOn) },
        actions = {
            // The last of them has one place, so that nothing moves.
            when (link.helps) {
                Helps.Nothing -> {
                    QuietButton(stringResource(R.string.another_code), onPair)
                }

                Helps.Trying -> {
                    MainButton(stringResource(R.string.try_again), tryAgain)
                    QuietButton(stringResource(R.string.another_code), onPair)
                }

                Helps.PairingAgain -> {
                    MainButton(stringResource(R.string.pair_again), onPair)
                }
            }
        },
    ) {
        Told(link.state, link.more)
    }
}

/** The host whose key the phone cannot read. Nothing was deleted, and nothing is by itself. */
@Composable
internal fun KeyUnreadableScreen(
    shown: Shown.KeyUnreadable,
    onTry: suspend () -> Unit,
    onPair: () -> Unit,
) {
    val tries = rememberTries(onTry)
    Page(
        heading = shownHostName(shown.host.name),
        picture = { HostPicture(shown.host.colour, works = tries.goOn) },
        actions = {
            MainButton(stringResource(R.string.try_again), tries::start)
            SecondButton(stringResource(R.string.pair_again), onPair)
        },
    ) {
        Told(stringResource(R.string.key_unreadable), stringResource(R.string.key_unreadable_body))
    }
}

/** The tries that the user asks for, one at a time. */
private class Tries(
    private val scope: CoroutineScope,
    private val onTry: suspend () -> Unit,
) {
    var goOn by mutableStateOf(false)
        private set

    fun start() {
        if (goOn) return
        goOn = true
        scope.launch {
            try {
                onTry()
            } finally {
                goOn = false
            }
        }
    }
}

@Composable
private fun rememberTries(onTry: suspend () -> Unit): Tries {
    val scope = rememberCoroutineScope()
    return remember(scope, onTry) { Tries(scope, onTry) }
}

/** TalkBack says it anew when it changes, as it does by itself. */
@Composable
private fun Told(
    state: String,
    more: String,
) {
    Column(
        modifier =
            Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(text = state, style = MaterialTheme.typography.titleMedium)
        Body(more)
    }
}
