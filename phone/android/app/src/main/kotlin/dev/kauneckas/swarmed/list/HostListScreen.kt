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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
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
import dev.kauneckas.swarmed.LinkWords
import dev.kauneckas.swarmed.OkButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.PageBehind
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.shownHostName
import dev.kauneckas.swarmed.spokenHostName

/** How high a row is at least, also one that has less to say. */
private val ROW = 64.dp

/** How much room a row has above what is in it, and below. */
private val ABOVE = 8.dp

/**
 * How many times as large as normal the text is where the words below the name need the whole width of
 * the row. Beside the picture a row would be higher than the screen of a small phone on its side.
 */
private const val LARGE_TEXT = 1.5f

/** Where the three dots are that lead to the host's own screen, from the top to the bottom. */
private val DOTS = listOf(0.15f, 0.5f, 0.85f)

/**
 * All hosts that the phone knows, in the order of their names, then the app's lock, and after it the
 * hosts that the user removed as long as there is something to say of them. So nothing moves as another
 * host is shown, and neither a host nor the lock does as one of the removed leaves for good.
 */
@Composable
internal fun HostListScreen(
    running: Running,
    shown: Shown,
    /** What the app's own screen says of the host that is [shown]. */
    words: LinkWords?,
    page: PageBehind,
) {
    val list = running.list
    val onPair = running.pairer::start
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
                        when {
                            opening == host.id -> {
                                RowStands.Opens
                            }

                            shown.host?.id == host.id -> {
                                RowStands.Shown(words, list.fits(words?.said))
                            }

                            host.stands != Stands.Paired -> {
                                RowStands.NotPaired
                            }

                            else -> {
                                RowStands.Paired(list.fits(host.said))
                            }
                        }
                    HostRow(host, stands, list, onPair)
                }
            }
            LockRow(running.lock)
            for (host in removed) key(host.id) { RemovedRow(host) { list.knows(host.id) } }
            // The last of all, so that no row moves as it comes and goes.
            shown.host?.let { NewerLine(it, page.newerOf(it)) }
        }
    }
}

/**
 * It leads to the host, and the dots at its end to what there is to change about it.
 *
 * What it says is no live region. The words of the host that is shown change with its link, and whoever
 * has the list read out to them is not to hear each of those while they are at another row.
 */
@Composable
private fun HostRow(
    host: KnownHost,
    stands: RowStands,
    list: HostList,
    onPair: () -> Unit,
) {
    val isRevoked = host.stands != Stands.Paired
    val isShown = stands is RowStands.Shown
    val isOpening = stands is RowStands.Opens
    val spoken = spokenHostName(host.name, host.colour)
    val state = stands.said()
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
        Row {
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
                WhoAndState(host, state, isOpening)
            }
            Box(Modifier.padding(top = ABOVE)) { More(host) { list.look(host) } }
        }
        if (isRevoked) SecondButton(stringResource(R.string.pair_again), onPair)
    }
}

/**
 * The picture is beside the name and the first line below it. It is not in the middle of the row, which
 * mostly has a line to spare.
 */
@Composable
private fun WhoAndState(
    host: KnownHost,
    state: String,
    isOpening: Boolean,
) {
    if (LocalDensity.current.fontScale < LARGE_TEXT) {
        BesideEachOther(alignment = Alignment.Top) {
            HostPicture(host.colour, works = isOpening)
            Column {
                Name(host.name)
                HowItStands(state)
            }
        }
    } else {
        Column {
            BesideEachOther {
                HostPicture(host.colour, works = isOpening)
                Name(host.name)
            }
            HowItStands(state)
        }
    }
}

@Composable
private fun InRow(
    modifier: Modifier,
    content: @Composable RowScope.() -> Unit,
) = BesideEachOther(modifier.heightIn(min = ROW).padding(vertical = ABOVE), content = content)

@Composable
private fun BesideEachOther(
    modifier: Modifier = Modifier,
    alignment: Alignment.Vertical = Alignment.CenterVertically,
    content: @Composable RowScope.() -> Unit,
) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = alignment,
        content = content,
    )
}

@Composable
private fun Name(name: String) {
    Text(
        text = shownHostName(name),
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.titleMedium,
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
