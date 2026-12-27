package dev.kauneckas.swarmed

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.HostColour

/**
 * A host's colour, which never stands without the host's name. The ring around it turns while the
 * phone [works] at reaching the host.
 */
@Composable
internal fun HostPicture(
    colour: HostColour,
    works: Boolean = false,
) {
    val word = stringResource(colour.word())
    Box(
        modifier = Modifier.size(PICTURE).semantics { contentDescription = word },
        contentAlignment = Alignment.Center,
    ) {
        val seen = colorResource(colour.resource)
        val still = MaterialTheme.colorScheme.outline
        Canvas(Modifier.size(PICTURE)) {
            drawCircle(color = seen, radius = 14.dp.toPx())
            val line = PICTURE_LINE.toPx()
            if (!works) {
                drawCircle(color = still, radius = (size.width - line) / 2, style = Stroke(line))
            }
        }
        if (works) WorkingPicture()
    }
}

/** What a colour is called, for whoever does not see it or tells it badly from another. */
internal fun HostColour.word(): Int =
    when (this) {
        HostColour.Blue -> R.string.colour_blue
        HostColour.Green -> R.string.colour_green
        HostColour.Violet -> R.string.colour_violet
        HostColour.Berry -> R.string.colour_berry
        HostColour.Grey -> R.string.colour_grey
    }

/** What a host is called here, or that it has no name. */
@Composable
internal fun shownHostName(name: String): String =
    name.ifEmpty { stringResource(R.string.host_without_name) }
