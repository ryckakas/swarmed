package dev.kauneckas.swarmed.pairing

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.HostPicture
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.hosts.HOST_NAME_LENGTH
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.shownName
import dev.kauneckas.swarmed.shownHostName
import dev.kauneckas.swarmed.word

/** The phone is paired by now: this is for the user to know the host by. */
@Composable
internal fun NamingScreen(
    step: Step.Naming,
    pairer: Pairer,
    all: List<KnownHost>,
) {
    Page(
        heading = stringResource(R.string.naming_heading),
        picture = { Host(step.name, step.colour) },
        actions = { MainButton(stringResource(R.string.done), pairer::nameHost) },
    ) {
        Body(stringResource(R.string.naming_body))
        Choices(step, all)
    }
}

/** The name and the colour to choose for a host, and whether another of [all] has both already. */
@Composable
internal fun Choices(
    knownBy: KnownBy,
    all: List<KnownHost>,
) {
    NameField(
        name = knownBy.name,
        onName = { knownBy.name = it.take(HOST_NAME_LENGTH) },
        label = stringResource(R.string.host_name),
        hint =
            stringResource(
                if (knownBy.notKept) R.string.host_name_not_kept else R.string.host_name_hint,
            ),
        wrong = knownBy.notKept,
    )
    Colours(knownBy.colour) { knownBy.colour = it }
    TwoAlike(knownBy.isTakenIn(all))
}

/** It is drawn at all times, so that it has its room, and is there for nobody while it is not so. */
@Composable
private fun TwoAlike(isSo: Boolean) {
    val said = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
    Text(
        text = stringResource(R.string.host_two_alike),
        modifier = if (isSo) said else Modifier.alpha(0f).clearAndSetSemantics {},
        style = MaterialTheme.typography.bodyMedium,
    )
}

/** The host as it is going to be shown, while the user chooses. */
@Composable
internal fun Host(
    name: String,
    colour: HostColour,
) {
    Row(
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        HostPicture(colour)
        Text(
            text = shownHostName(shownName(name)),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.titleLarge,
        )
    }
}

/** A field for a name: a phone's or a host's. What is said below it has its room from the start. */
@Composable
internal fun NameField(
    name: String,
    onName: (String) -> Unit,
    label: String,
    hint: String,
    wrong: Boolean = false,
) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    OutlinedTextField(
        value = name,
        onValueChange = onName,
        modifier = Modifier.fillMaxWidth(),
        label = { Text(label) },
        supportingText = { Text(hint) },
        isError = wrong,
        keyboardOptions =
            KeyboardOptions(
                capitalization = KeyboardCapitalization.Words,
                imeAction = ImeAction.Done,
            ),
        singleLine = true,
        colors = OutlinedTextFieldDefaults.colors(unfocusedBorderColor = quiet),
    )
}

/** The colours to choose from, and the word for the chosen one, since not everybody tells all apart. */
@Composable
private fun Colours(
    chosen: HostColour,
    onChoose: (HostColour) -> Unit,
) {
    val title = stringResource(R.string.host_colour)
    Column {
        Text(text = title, style = MaterialTheme.typography.labelLarge)
        FlowRow(
            modifier = Modifier.selectableGroup().semantics { contentDescription = title },
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            HostColour.entries.forEach { colour ->
                ColourChoice(colour, chosen = colour == chosen) { onChoose(colour) }
            }
        }
        Body(stringResource(chosen.word()))
    }
}

@Composable
private fun ColourChoice(
    colour: HostColour,
    chosen: Boolean,
    onChoose: () -> Unit,
) {
    val word = stringResource(colour.word())
    val seen = colorResource(colour.resource)
    val ring = MaterialTheme.colorScheme.onBackground
    Box(
        modifier =
            Modifier
                .size(48.dp)
                .selectable(selected = chosen, role = Role.RadioButton, onClick = onChoose)
                .semantics { contentDescription = word },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(40.dp)) {
            drawCircle(color = seen, radius = size.width * 0.34f)
            if (chosen) {
                val line = 2.dp.toPx()
                drawCircle(color = ring, radius = size.width / 2 - line, style = Stroke(line))
            }
        }
    }
}
