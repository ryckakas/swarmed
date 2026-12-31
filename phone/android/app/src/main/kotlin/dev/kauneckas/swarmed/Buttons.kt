package dev.kauneckas.swarmed

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/**
 * Narrow, so that a label of three or four words stays on one line on a small phone with the largest
 * text. The sign that a button is busy stands beside its label, so such a label has to be short.
 */
private val BUTTON_EDGE = PaddingValues(horizontal = 8.dp, vertical = 8.dp)

/** What is done first. While it is [busy] it says so, and has kept the room for that. */
@Composable
internal fun MainButton(
    text: String,
    onClick: () -> Unit,
    busy: String? = null,
) {
    Button(
        onClick = onClick,
        modifier = Modifier.asWideAsThePage(busy),
        contentPadding = BUTTON_EDGE,
    ) { Label(text, busy) }
}

@Composable
internal fun SecondButton(
    text: String,
    onClick: () -> Unit,
    busy: String? = null,
) {
    OutlinedButton(
        onClick = onClick,
        modifier = Modifier.asWideAsThePage(busy),
        colors =
            ButtonDefaults.outlinedButtonColors(
                contentColor = MaterialTheme.colorScheme.onBackground,
            ),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.onSurfaceVariant),
        contentPadding = BUTTON_EDGE,
    ) { Label(text, busy) }
}

@Composable
internal fun QuietButton(
    text: String,
    onClick: () -> Unit,
) {
    TextButton(
        onClick = onClick,
        modifier = Modifier.asWideAsThePage(null),
        contentPadding = BUTTON_EDGE,
    ) { Label(text, null) }
}

/** Beside what the user has to have read before it goes. */
@Composable
internal fun OkButton(
    onClick: () -> Unit,
    colour: Color = MaterialTheme.colorScheme.primary,
    isEnabled: Boolean = true,
) = LineButton(stringResource(R.string.ok), onClick, colour, isEnabled)

/** At the end of a line of words, and as high as that at least. */
@Composable
internal fun LineButton(
    text: String,
    onClick: () -> Unit,
    colour: Color = MaterialTheme.colorScheme.primary,
    isEnabled: Boolean = true,
) {
    TextButton(
        onClick = onClick,
        modifier = Modifier.heightIn(min = 48.dp),
        enabled = isEnabled,
        // It is not enabled only where nobody sees it, and there it is not to change.
        colors =
            ButtonDefaults.textButtonColors(
                contentColor = colour,
                disabledContentColor = colour,
            ),
    ) { Text(text) }
}

private fun Modifier.asWideAsThePage(busy: String?): Modifier =
    fillMaxWidth()
        .heightIn(min = 48.dp)
        .semantics { if (busy != null) stateDescription = busy }

@Composable
private fun Label(
    text: String,
    busy: String?,
) {
    Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Text(text = text, textAlign = TextAlign.Center)
        if (busy != null) {
            CircularProgressIndicator(
                modifier = Modifier.align(Alignment.CenterStart).size(18.dp),
                color = LocalContentColor.current,
                strokeWidth = 2.dp,
            )
        }
    }
}
