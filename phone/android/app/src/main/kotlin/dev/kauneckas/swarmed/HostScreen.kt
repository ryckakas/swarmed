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
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import kotlinx.coroutines.launch

/** The host that the phone is paired with, and how the link to it stands. */
@Composable
internal fun HostScreen(
    shown: Shown.OnHost,
    onPair: () -> Unit,
) {
    val standing by shown.link.collectAsState()
    val link = standing.words()
    Page(
        heading = shownHostName(shown.host.name),
        picture = { HostPicture(shown.host.colour, works = link.works) },
        actions = {
            // One takes the place of the other, so that nothing moves.
            if (link.pairAgain) {
                MainButton(stringResource(R.string.pair_again), onPair)
            } else {
                QuietButton(stringResource(R.string.another_code), onPair)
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
    val scope = rememberCoroutineScope()
    var tries by remember { mutableStateOf(false) }
    Page(
        heading = shownHostName(shown.host.name),
        picture = { HostPicture(shown.host.colour, works = tries) },
        actions = {
            MainButton(
                text = stringResource(R.string.try_again),
                onClick = {
                    scope.launch {
                        tries = true
                        onTry()
                        tries = false
                    }
                },
            )
            SecondButton(stringResource(R.string.pair_again), onPair)
        },
    ) {
        Told(stringResource(R.string.key_unreadable), stringResource(R.string.key_unreadable_body))
    }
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

/** What is said of a link. */
private class LinkWords(
    val state: String,
    val more: String = "",
    /** Whether the phone is at it. */
    val works: Boolean = false,
    /** Whether only pairing again helps. */
    val pairAgain: Boolean = false,
)

@Composable
private fun Standing?.words(): LinkWords =
    when (this) {
        null -> {
            connecting("")
        }

        is Standing.Reaching -> {
            connecting(why?.words().orEmpty())
        }

        is Standing.Up -> {
            LinkWords(way.words(), stringResource(R.string.link_version, welcome.version))
        }

        is Standing.Over -> {
            over(why)
        }

        is Standing.Stopped -> {
            LinkWords(
                stringResource(R.string.link_stopped),
                stringResource(R.string.link_stopped_body),
            )
        }

        is Broke -> {
            LinkWords(
                stringResource(R.string.broke_heading),
                stringResource(R.string.link_broke_body, place),
            )
        }
    }

@Composable
private fun connecting(more: String) =
    LinkWords(stringResource(R.string.link_connecting), more, works = true)

@Composable
private fun Way.words(): String =
    when (this) {
        Way.Direct -> stringResource(R.string.link_direct)
        Way.Relay -> stringResource(R.string.link_relay)
    }

/** Why the last try failed, while the phone tries on. */
@Composable
private fun ReachFailed.words(): String =
    when (this) {
        is ReachFailed.NotPaired -> stringResource(R.string.link_not_paired_body)
        is ReachFailed.TryAgain -> stringResource(R.string.link_try_again)
        is ReachFailed.VersionsDoNotFit -> words()
        is ReachFailed.NotReached -> how.words()
    }

@Composable
private fun ReachFailed.VersionsDoNotFit.words(): String =
    when (older) {
        Side.App -> stringResource(R.string.link_app_too_old, hostVersion)
        Side.Host -> stringResource(R.string.link_host_too_old, hostVersion)
    }

@Composable
private fun Unreached.words(): String =
    when (this) {
        Unreached.Phone -> stringResource(R.string.link_no_connection)
        Unreached.NoAnswer -> stringResource(R.string.link_no_answer)
        Unreached.Refused -> stringResource(R.string.link_not_taken)
        Unreached.Silent -> stringResource(R.string.link_silent)
    }

/** The phone tries no more. */
@Composable
private fun over(why: ReachFailed): LinkWords =
    when (why) {
        is ReachFailed.NotPaired -> {
            LinkWords(stringResource(R.string.link_not_paired), why.words(), pairAgain = true)
        }

        is ReachFailed.VersionsDoNotFit -> {
            val update =
                when (why.older) {
                    Side.App -> R.string.app_too_old_heading
                    Side.Host -> R.string.host_too_old_heading
                }
            LinkWords(stringResource(update), why.words())
        }

        is ReachFailed.TryAgain, is ReachFailed.NotReached -> {
            LinkWords(
                stringResource(R.string.link_given_up),
                stringResource(R.string.link_given_up_body),
                pairAgain = true,
            )
        }
    }
