package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.notices.NoticesStand

/** What the row shows. */
internal class NoticesRowShows(
    /** Null for a host that the phone is not paired with. */
    val stand: NoticesStand?,
    /** What came of the user's last press, for as long as it takes the place of how things stand. */
    val came: NoticesCame? = null,
    /** Whether the host is sending a sample just now. */
    val isTrying: Boolean = false,
    /** Whether the user pressed something here, and so waits to hear of it. */
    val wasPressed: Boolean = false,
)

/** What the user can press in it. */
internal class NoticesPresses(
    val onTurn: (Boolean) -> Unit,
    val onTry: () -> Unit,
    val onSettings: () -> Unit,
)

/**
 * The notices of one host, called [host], on a phone that is locked. The name and the words are one
 * switch, also for TalkBack, and below them is what helps, where something does.
 *
 * - **It shows how the notices stand, and not what was pressed:** it is on once that is kept.
 * - **It keeps the room of the longest that it can say of this host, and of a button.** So nothing below
 *   it moves as Google and the host answer, one after the other, long after the press.
 * - **It is read out by itself only after a press.** All else that changes it is nobody's news.
 */
@Composable
internal fun NoticesRow(
    host: String,
    shows: NoticesRowShows,
    presses: NoticesPresses,
) {
    val isOn = shows.stand != null && shows.stand != NoticesStand.Off
    val names = hostInWords(host)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Column(
            modifier =
                Modifier
                    .clip(RoundedCornerShape(12.dp))
                    .toggleable(
                        value = isOn,
                        enabled = shows.stand != null,
                        role = Role.Switch,
                        onValueChange = presses.onTurn,
                    ).semantics { if (shows.wasPressed) liveRegion = LiveRegionMode.Polite }
                    .padding(vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = stringResource(R.string.notices_row),
                    modifier = Modifier.weight(1f),
                    style = MaterialTheme.typography.titleMedium,
                )
                Switch(
                    checked = isOn,
                    onCheckedChange = null,
                    enabled = shows.stand != null,
                    colors = switchColours(),
                )
            }
            Box {
                RoomOf { for (words in allThatTheRowSays(names)) Words(words) }
                Says(shows, names)
            }
        }
        HelpButton(shows, presses)
    }
}

@Composable
private fun Says(
    shows: NoticesRowShows,
    names: HostInWords,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (shows.came == null && shows.stand == NoticesStand.BeingSetUp) {
            // The words beside it say the same.
            CircularProgressIndicator(
                modifier = Modifier.size(14.dp).clearAndSetSemantics {},
                strokeWidth = 2.dp,
            )
        }
        Words(shows.came?.said(names) ?: (shows.stand ?: NoticesStand.Off).said(names))
    }
}

/** The one button that helps, or its room. */
@Composable
private fun HelpButton(
    shows: NoticesRowShows,
    presses: NoticesPresses,
) {
    val tries = stringResource(R.string.notices_try)
    val settings = stringResource(R.string.notices_open_settings)
    Box {
        RoomOf { for (text in listOf(tries, settings)) SecondButton(text, onClick = {}) }
        when (shows.stand) {
            is NoticesStand.On -> {
                val busy = stringResource(R.string.trying).takeIf { shows.isTrying }
                SecondButton(tries, presses.onTry, busy)
            }

            is NoticesStand.NoPermission -> {
                SecondButton(settings, presses.onSettings)
            }

            else -> {}
        }
    }
}

/** Takes the room that the largest of these [things] would, and has nothing of them be there. */
@Composable
private fun RoomOf(things: @Composable () -> Unit) {
    Layout(things, Modifier.clearAndSetSemantics {}) { all, given ->
        val sizes = all.map { it.measure(given) }
        layout(sizes.maxOf { it.width }, sizes.maxOf { it.height }) {}
    }
}
