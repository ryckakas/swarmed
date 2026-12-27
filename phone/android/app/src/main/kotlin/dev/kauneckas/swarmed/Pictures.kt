package dev.kauneckas.swarmed

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp

/** The size of every picture but the number. */
internal val PICTURE = 48.dp

/** How thick the lines of a picture are. */
internal val PICTURE_LINE = 4.dp

/** Something runs. */
@Composable
internal fun WorkingPicture() {
    CircularProgressIndicator(
        modifier = Modifier.size(PICTURE),
        color = MaterialTheme.colorScheme.primary,
        strokeWidth = PICTURE_LINE,
        trackColor = MaterialTheme.colorScheme.outline,
        gapSize = 0.dp,
    )
}

/** The three corners of a code, and a dot for the rest. */
@Composable
internal fun CodePicture() {
    val colour = MaterialTheme.colorScheme.primary
    Canvas(Modifier.size(PICTURE)) {
        val line = PICTURE_LINE.toPx()
        val corner = 19.dp.toPx()
        val far = size.width - corner
        for (at in listOf(Offset.Zero, Offset(far, 0f), Offset(0f, far))) {
            drawRoundRect(
                color = colour,
                topLeft = at + Offset(line / 2, line / 2),
                size = Size(corner - line, corner - line),
                cornerRadius = CornerRadius(line),
                style = Stroke(line),
            )
        }
        val middle = Offset(far + corner / 2, far + corner / 2)
        drawCircle(color = colour, radius = line, center = middle)
    }
}

/** Something has ended, and says why below. It is still, since nothing runs any more. */
@Composable
internal fun EndedPicture() {
    val colour = MaterialTheme.colorScheme.onSurfaceVariant
    Canvas(Modifier.size(PICTURE)) {
        val line = PICTURE_LINE.toPx()
        val middle = size.width / 2
        drawCircle(color = colour, radius = middle - line / 2, style = Stroke(line))
        drawLine(
            color = colour,
            start = Offset(middle, 14.dp.toPx()),
            end = Offset(middle, 26.dp.toPx()),
            strokeWidth = line,
            cap = StrokeCap.Round,
        )
        drawCircle(
            color = colour,
            radius = 2.5.dp.toPx(),
            center = Offset(middle, 34.dp.toPx()),
        )
    }
}
