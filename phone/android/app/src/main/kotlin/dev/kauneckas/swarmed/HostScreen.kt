package dev.kauneckas.swarmed

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Sight
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds

/**
 * The host that the phone is paired with, and how things stand with it. It is there while the host's
 * [page] is not to be seen: until that has drawn something, and for as long as [Sight] says.
 *
 * **Its parts keep their places while the words change.** What runs has a ring that turns, and what
 * waits for something else a still one. The last button is always there, and whatever comes with a
 * change comes above it.
 */
@Composable
internal fun HostScreen(
    shown: Shown.OnHost,
    network: Network,
    page: PageBehind,
    onTry: suspend () -> Unit,
    onPair: () -> Unit,
) {
    val words = shown.words(network, page)
    val tries = rememberTries(onTry)
    val isOver = words.helps == Helps.PairingAgain
    BackHandler(enabled = page.sight.leadsBack, onBack = page.onBack)
    Page(
        heading = shownHostName(shown.host.name),
        picture = {
            // Another picture, so that nobody takes this for a host that does not answer.
            if (isOver) EndedPicture() else HostPicture(shown.host.colour, words.works)
        },
        actions = {
            if (words.helps == Helps.Trying) {
                val isMissing = page.stands is PageStands.Not || page.stands is PageStands.Unfit
                TryButton(tries, if (isMissing) page.onTry else tries::start)
            }
            if (page.sight.leadsBack) {
                SecondButton(stringResource(R.string.to_the_page), page.onBack)
            }
            if (isOver) {
                MainButton(stringResource(R.string.pair_again), onPair)
            } else {
                QuietButton(stringResource(R.string.another_code), onPair)
            }
        },
    ) {
        Told(words.state, words.more)
        NewerApp(page.newer)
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
            TryButton(tries, tries::start)
            SecondButton(stringResource(R.string.pair_again), onPair)
        },
    ) {
        Told(stringResource(R.string.key_unreadable), paragraphs(R.string.key_unreadable_body))
    }
}

/**
 * The tries that the user asks for, one at a time. Each is seen to go on for a moment, also one that is
 * begun at once and changes nothing that is said.
 */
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
                delay(SEEN)
            } finally {
                goOn = false
            }
        }
    }

    private companion object {
        val SEEN = 1.seconds
    }
}

@Composable
private fun rememberTries(onTry: suspend () -> Unit): Tries {
    val scope = rememberCoroutineScope()
    val latest by rememberUpdatedState(onTry)
    return remember(scope) { Tries(scope) { latest() } }
}

@Composable
private fun TryButton(
    tries: Tries,
    onClick: () -> Unit,
) {
    val busy = stringResource(R.string.trying).takeIf { tries.goOn }
    MainButton(stringResource(R.string.try_again), onClick, busy)
}

/** TalkBack says it anew when it changes, as it does by itself. */
@Composable
private fun Told(
    state: String,
    more: List<String>,
) {
    Column(
        modifier =
            Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(text = state, style = MaterialTheme.typography.titleMedium)
        more.forEach { Body(it) }
    }
}

/**
 * What the host's page says that a newer app would add, in its own [lines]. They come from another
 * computer, so they are text and nothing else, under words of the app's own that say what they are.
 */
@Composable
private fun NewerApp(lines: List<String>) {
    if (lines.isEmpty()) return
    Column(
        modifier = Modifier.padding(top = 12.dp).semantics(mergeDescendants = true) {},
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(stringResource(R.string.newer_adds), style = MaterialTheme.typography.titleSmall)
        lines.forEach { Body(it) }
    }
}
