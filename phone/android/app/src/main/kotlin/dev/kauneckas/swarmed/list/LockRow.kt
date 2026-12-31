package dev.kauneckas.swarmed.list

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.lock.AppLock
import dev.kauneckas.swarmed.lock.SwitchStands
import dev.kauneckas.swarmed.lock.SwitchStands.Says
import dev.kauneckas.swarmed.lock.allThatTheRowSays
import dev.kauneckas.swarmed.lock.said

/** To turn the [lock] on is done at once. To turn it off has Android ask first. */
@Composable
internal fun LockRow(lock: AppLock) {
    val stands by lock.switch.stands.collectAsState()
    LockRow(stands, { if (it) lock.turnOn() else lock.turnOff() })
}

/**
 * The app's lock. All of the row is one switch, also for TalkBack.
 *
 * - **It shows how the lock [stands], and not what was pressed:** while Android asks whether the user
 *   may turn it off it is on, and stays so without a proof.
 * - **It keeps the room of the longest that it can say** on this [android], so nothing below it moves
 *   as the lock is turned off or on. The words have the whole width for that, below the switch.
 * - **It is read out by itself only where a press came to nothing,** as nothing else tells whoever
 *   cannot see it.
 */
@Composable
internal fun LockRow(
    stands: SwitchStands,
    onTurn: (Boolean) -> Unit,
    android: Int = Build.VERSION.SDK_INT,
) {
    val canTurn = stands.says != Says.NoScreenLock
    Column(
        modifier =
            Modifier
                .clip(RoundedCornerShape(12.dp))
                .toggleable(
                    value = stands.isOn,
                    enabled = canTurn,
                    role = Role.Switch,
                    onValueChange = onTurn,
                ).semantics { if (stands.says in cameToNothing) liveRegion = LiveRegionMode.Polite }
                .padding(vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = stringResource(R.string.lock_row),
                modifier = Modifier.weight(1f),
                style = MaterialTheme.typography.titleMedium,
            )
            Switch(
                checked = stands.isOn,
                onCheckedChange = null,
                enabled = canTurn,
                colors = switchColours(),
            )
        }
        Box {
            for (words in allThatTheRowSays(android)) {
                Words(words, Modifier.alpha(0f).clearAndSetSemantics {})
            }
            Words(stands.says.said(android))
        }
    }
}

private val cameToNothing = setOf(Says.NotKept, Says.CannotAsk)

@Composable
internal fun Words(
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

/** Off it would be drawn in the colour of a thin line, which is too faint for what can be pressed. */
@Composable
internal fun switchColours(): SwitchColors =
    with(MaterialTheme.colorScheme) {
        SwitchDefaults.colors(
            uncheckedThumbColor = onSurfaceVariant,
            uncheckedBorderColor = onSurfaceVariant,
            uncheckedTrackColor = background,
        )
    }
