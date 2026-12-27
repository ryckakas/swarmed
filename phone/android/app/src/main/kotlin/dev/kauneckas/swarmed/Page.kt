package dev.kauneckas.swarmed

import android.content.res.Configuration
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The room at both sides of everything the app shows. */
internal val PAGE_SIDE = 24.dp

/** How high a line is, measured by the size of its text. */
private const val LINE_WITH_ROOM = 1.25f

/**
 * What every screen of the app's own is drawn on, so that nothing moves as one follows another.
 *
 * - **The picture has the same room on all of them,** also where there is none: a ring that turns
 *   gives way to the number, and the words below stay where they are.
 * - **The words begin at the top, and what can be pressed stands at the bottom,** always in sight.
 *   The words scroll when large text leaves too little room. With the phone on its side the buttons
 *   are beside them.
 * - **TalkBack says the [heading]** when one of these takes the place of another.
 */
@Composable
internal fun Page(
    heading: String,
    picture: @Composable () -> Unit,
    actions: @Composable ColumnScope.() -> Unit = {},
    words: @Composable ColumnScope.() -> Unit = {},
) {
    // Not by the height, which the keyboard changes while somebody types.
    val onItsSide =
        LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    val page = Modifier.fillMaxSize().semantics { paneTitle = heading }
    if (onItsSide) {
        Row(page.padding(horizontal = PAGE_SIDE), Arrangement.spacedBy(PAGE_SIDE)) {
            Words(Modifier.weight(1f), heading, picture, words)
            val scroll = Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState())
            Actions(scroll.padding(top = 8.dp), actions)
        }
    } else {
        Column(page.padding(horizontal = PAGE_SIDE)) {
            Words(Modifier.weight(1f), heading, picture, words)
            Actions(Modifier.fillMaxWidth().padding(top = 8.dp), actions)
        }
    }
}

/** Text under a heading. */
@Composable
internal fun Body(text: String) {
    Text(
        text = text,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyLarge,
    )
}

@Composable
private fun Words(
    modifier: Modifier,
    heading: String,
    picture: @Composable () -> Unit,
    words: @Composable ColumnScope.() -> Unit,
) {
    val scroll = rememberScrollState()
    Column(modifier) {
        Column(
            modifier =
                Modifier
                    .weight(1f)
                    .verticalScroll(scroll)
                    .fillMaxWidth()
                    .padding(vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier.fillMaxWidth().height(pictureHeight()),
                contentAlignment = Alignment.CenterStart,
            ) { picture() }
            Text(
                text = heading,
                modifier = Modifier.semantics { heading() },
                style = MaterialTheme.typography.headlineSmall,
            )
            words()
        }
        // Says that the words go on below it. Its room is there even when it is not.
        val more = MaterialTheme.colorScheme.onSurfaceVariant
        HorizontalDivider(color = if (scroll.canScrollForward) more else Color.Transparent)
    }
}

@Composable
private fun Actions(
    modifier: Modifier,
    actions: @Composable ColumnScope.() -> Unit,
) {
    Column(modifier, Arrangement.spacedBy(8.dp), content = actions)
}

/** High enough for a line of the largest text there is, since the number is one. */
@Composable
private fun pictureHeight(): Dp {
    val largest = MaterialTheme.typography.displayLarge.fontSize
    return with(LocalDensity.current) { largest.toDp() } * LINE_WITH_ROOM
}
