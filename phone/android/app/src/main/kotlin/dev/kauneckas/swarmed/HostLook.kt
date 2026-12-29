package dev.kauneckas.swarmed

import android.text.BidiFormatter
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.LayoutDirection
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
    if (name.isEmpty()) stringResource(R.string.host_without_name) else amongWords(name)

/**
 * A [text] of somebody else's as it can stand in a sentence of the app's own.
 *
 * One that is written the other way round than the words it stands among gets signs around it that
 * show nothing, so that neither changes the order of the other.
 */
@Composable
internal fun amongWords(text: String): String {
    val isRightToLeft = LocalLayoutDirection.current == LayoutDirection.Rtl
    return BidiFormatter.getInstance(isRightToLeft).unicodeWrap(text)
}

/** The same with the word for its colour, by which two of one name are told apart when read out. */
@Composable
internal fun spokenHostName(
    name: String,
    colour: HostColour,
): String = stringResource(R.string.host_spoken, shownHostName(name), stringResource(colour.word()))
