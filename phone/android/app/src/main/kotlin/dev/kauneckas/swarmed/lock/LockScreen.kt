package dev.kauneckas.swarmed.lock

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.PICTURE
import dev.kauneckas.swarmed.PICTURE_LINE
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.decoration

/**
 * All that there is to see of the app while it is locked. It names no host, and Android's dialog lies
 * over it while that is open.
 */
@Composable
internal fun LockScreen(
    /** Why Android could not ask, in its own words, or null. */
    says: String?,
    onUnlock: () -> Unit,
) {
    Page(
        heading = stringResource(R.string.lock_heading),
        picture = decoration { LockPicture() },
        actions = { MainButton(stringResource(R.string.lock_unlock), onUnlock) },
    ) {
        // TalkBack says it anew when it changes, as the dialog has closed by then.
        Column(
            modifier =
                Modifier.semantics(mergeDescendants = true) {
                    liveRegion = LiveRegionMode.Polite
                },
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Body(stringResource(R.string.lock_body))
            if (says != null) Body(stringResource(R.string.lock_failed, says))
        }
    }
}

/** A padlock. It begins where the words below it do, as the pictures of the other screens. */
@Composable
private fun LockPicture() {
    val colour = MaterialTheme.colorScheme.primary
    Canvas(Modifier.size(PICTURE)) {
        val line = PICTURE_LINE.toPx()
        val body = Size(40.dp.toPx(), 26.dp.toPx())
        val middle = body.width / 2
        val top = 20.dp.toPx()
        val bow = 9.dp.toPx()
        drawArc(
            color = colour,
            startAngle = 180f,
            sweepAngle = 180f,
            useCenter = false,
            topLeft = Offset(middle - bow, line / 2),
            size = Size(bow * 2, bow * 2),
            style = Stroke(line),
        )
        for (x in listOf(middle - bow, middle + bow)) {
            drawLine(colour, Offset(x, line / 2 + bow), Offset(x, top), strokeWidth = line)
        }
        drawRoundRect(
            color = colour,
            topLeft = Offset(0f, top),
            size = body,
            cornerRadius = CornerRadius(line),
        )
    }
}
