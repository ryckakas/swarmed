package dev.kauneckas.swarmed.list

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.HostPicture
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.OkButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.shownHostName
import dev.kauneckas.swarmed.spokenHostName
import kotlinx.coroutines.flow.MutableStateFlow

/** How high a row is at least, with its name and how it stands on a line each. */
private val ROW = 64.dp

/** Where the three dots are that lead to the host's own screen, from the top to the bottom. */
private val DOTS = listOf(0.15f, 0.5f, 0.85f)

/**
 * All hosts that the phone knows, in the order of their names, and after them those that the user
 * removed as long as there is something to say of them. So nothing moves as another host is shown, and
 * no host does as one of the others leaves for good.
 */
@Composable
internal fun HostListScreen(
    list: HostList,
    shown: Shown,
    network: Network,
    onPair: () -> Unit,
) {
    val isConnected = shown.isConnected(network)
    val all by list.all.collectAsState()
    val removed by list.removed.collectAsState()
    val opening by list.opening.collectAsState()
    Page(
        heading = stringResource(R.string.your_hosts),
        picture = null,
        actions = { SecondButton(stringResource(R.string.another_host), onPair) },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (host in all) {
                key(host.id) {
                    val stands =
                        if (opening ==
                            host.id
                        ) {
                            RowStands.Opens
                        } else {
                            host.standsBy(shown, isConnected)
                        }
                    HostRow(host, stands, list, onPair)
                }
            }
            for (host in removed) key(host.id) { RemovedRow(host) { list.knows(host.id) } }
        }
    }
}

/** How a host stands, as its row says it. */
private enum class RowStands(
    val words: Int,
) {
    Shown(R.string.host_shown),

    /** Why that is so, the host's own screen says. */
    ShownWithoutLink(R.string.host_shown_no_link),
    Paired(R.string.host_paired),
    Opens(R.string.host_opens),
    NotPaired(R.string.host_not_paired),

    /** Known of the host that is shown alone: no key is opened just to say this. */
    KeyUnreadable(R.string.host_key_unreadable),
}

/** Without a network Android says so first, and the link may take a while to find out. */
@Composable
private fun Shown.isConnected(network: Network): Boolean {
    val link by ((this as? Shown.OnHost)?.link ?: noLink).collectAsState()
    return link is Standing.Up && network != Network.None
}

private val noLink = MutableStateFlow<Standing?>(null)

private fun KnownHost.standsBy(
    shown: Shown,
    isConnected: Boolean,
): RowStands {
    val isShown = shown.host?.id == id
    return when {
        stands != Stands.Paired -> RowStands.NotPaired
        isShown && shown is Shown.KeyUnreadable -> RowStands.KeyUnreadable
        isShown && isConnected -> RowStands.Shown
        isShown -> RowStands.ShownWithoutLink
        else -> RowStands.Paired
    }
}

private val ofTheShown =
    setOf(RowStands.Shown, RowStands.ShownWithoutLink, RowStands.KeyUnreadable)

/** It leads to the host, and the dots at its end to what there is to change about it. */
@Composable
private fun HostRow(
    host: KnownHost,
    stands: RowStands,
    list: HostList,
    onPair: () -> Unit,
) {
    val isRevoked = stands == RowStands.NotPaired
    val isShown = stands in ofTheShown
    val isOpening = stands == RowStands.Opens
    val spoken = spokenHostName(host.name, host.colour)
    val state = stringResource(stands.words)
    val behind = with(MaterialTheme.colorScheme) { if (isShown) surface else background }
    val leads =
        if (isRevoked) {
            Modifier
        } else {
            Modifier.clickable(
                onClickLabel = stringResource(R.string.host_show),
                role = Role.Button,
            ) { list.choose(host.id) }
        }
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            InRow(
                modifier =
                    Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(12.dp))
                        .background(behind)
                        .then(leads)
                        .clearAndSetSemantics {
                            contentDescription = spoken
                            stateDescription = state
                            if (isOpening) progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate
                        },
            ) {
                HostPicture(host.colour, works = isOpening)
                NameAndState(host.name, state)
            }
            More(host) { list.look(host) }
        }
        if (isRevoked) SecondButton(stringResource(R.string.pair_again), onPair)
    }
}

@Composable
private fun InRow(
    modifier: Modifier,
    content: @Composable RowScope.() -> Unit,
) {
    Row(
        modifier = modifier.heightIn(min = ROW).padding(vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

@Composable
private fun NameAndState(
    name: String,
    state: String,
) {
    Column {
        Text(
            text = shownHostName(name),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.titleMedium,
        )
        State(state)
    }
}

/**
 * It has the room of the longest there is. With the largest text on a small phone that is more than one
 * line, and the rows would move as a link comes and goes.
 */
@Composable
private fun State(state: String) {
    Box {
        for (each in RowStands.entries) StateLine(stringResource(each.words), Modifier.alpha(0f))
        StateLine(state)
    }
}

@Composable
private fun StateLine(
    text: String,
    modifier: Modifier = Modifier,
) {
    Text(
        text = text,
        modifier = modifier,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
    )
}

/** Three dots, for the name, the colour and the unpairing of this [host]. */
@Composable
private fun More(
    host: KnownHost,
    onPress: () -> Unit,
) {
    val spoken = stringResource(R.string.host_more, spokenHostName(host.name, host.colour))
    val colour = MaterialTheme.colorScheme.onSurfaceVariant
    IconButton(
        onClick = onPress,
        modifier = Modifier.size(48.dp).semantics { contentDescription = spoken },
    ) {
        Canvas(Modifier.size(20.dp)) {
            for (y in DOTS) {
                drawCircle(colour, 2.dp.toPx(), Offset(size.width / 2, size.height * y))
            }
        }
    }
}

/**
 * A host that the user removed. While it [is asked][RemovedHost.isAsked] to take the phone off its list
 * its ring turns. After that the user has to know that it may not have done so.
 */
@Composable
internal fun RemovedRow(
    host: RemovedHost,
    onKnown: () -> Unit,
) {
    val says = if (host.isAsked) R.string.removed_asked else R.string.removed_may_list
    Row(verticalAlignment = Alignment.CenterVertically) {
        InRow(Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }) {
            HostPicture(host.colour, works = host.isAsked)
            Text(
                text = stringResource(says, shownHostName(host.name)),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        if (!host.isAsked) OkButton(onKnown)
    }
}
