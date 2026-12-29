package dev.kauneckas.swarmed

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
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
import androidx.compose.material3.DividerDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.keepScreenOn
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.max

/** The room at both sides of everything the app shows. */
internal val PAGE_SIDE = 24.dp

/** How high a line is, measured by the size of its text. */
private const val LINE_WITH_ROOM = 1.25f

/**
 * What every screen of the app's own is drawn on, so that nothing moves as one follows another.
 *
 * - **The picture has the same room on all of them:** a ring that turns gives way to the number, and
 *   the words below stay where they are. Only a [decoration] has none in a short window.
 * - **The words begin at the top, and what can be pressed stands at the bottom,** in sight. The words
 *   scroll when large text leaves too little room. With the phone on its side the buttons are beside
 *   them, at the bottom too: so the last one has one place, however many come and go above it.
 * - **Buttons that would take more than half of the page follow the words instead,** and all of it
 *   scrolls. With large text and the keyboard open they would leave no line of the words.
 * - **TalkBack says the [heading]** when one of these takes the place of another.
 *
 * With [staysOn] the screen does not go dark by itself while this is shown.
 */
@Composable
internal fun Page(
    heading: String,
    picture: (@Composable () -> Unit)?,
    staysOn: Boolean = false,
    actions: @Composable ColumnScope.() -> Unit = {},
    words: @Composable ColumnScope.() -> Unit = {},
) {
    val page =
        Modifier
            .fillMaxSize()
            .semantics { paneTitle = heading }
            .then(if (staysOn) Modifier.keepScreenOn() else Modifier)
    if (isOnItsSide()) {
        Row(page.padding(horizontal = PAGE_SIDE), Arrangement.spacedBy(PAGE_SIDE)) {
            Words(Modifier.weight(1f), heading, picture, words)
            val scroll = Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState())
            Actions(scroll.padding(top = 8.dp), actions)
        }
    } else {
        Upright(
            modifier = page.padding(horizontal = PAGE_SIDE),
            words = { Words(Modifier, heading, picture, words) },
            actions = { Actions(Modifier.padding(top = 8.dp), actions) },
        )
    }
}

/** The [actions] below the [words]: at the bottom, or right after them if they are too high for it. */
@Composable
private fun Upright(
    modifier: Modifier,
    words: @Composable () -> Unit,
    actions: @Composable () -> Unit,
) {
    val scroll = rememberScrollState()
    Column(modifier) {
        BoxWithConstraints(Modifier.weight(1f)) {
            val page = constraints.maxHeight
            Layout(
                contents = listOf(words, actions),
                modifier = Modifier.verticalScroll(scroll),
            ) { (above, below), given ->
                val width = given.maxWidth
                val buttons = below.single().measure(Constraints.fixedWidth(width))
                val left = page - buttons.height
                val height =
                    if (buttons.height > page / 2) {
                        max(left, above.single().maxIntrinsicHeight(width))
                    } else {
                        left
                    }
                val text = above.single().measure(Constraints.fixed(width, height))
                layout(width, height + buttons.height) {
                    text.place(0, 0)
                    buttons.place(0, height)
                }
            }
        }
        GoesOn(scroll)
    }
}

/**
 * A line that says that there is more below it. Its room is there even when it is not.
 *
 * Whether there is more is known once the words are measured, and until then [scroll] says yes. So
 * this asks only as it draws, which is after that and in the same frame.
 */
@Composable
internal fun GoesOn(
    scroll: ScrollState,
    more: Color = MaterialTheme.colorScheme.onSurfaceVariant,
) {
    Canvas(Modifier.fillMaxWidth().height(DividerDefaults.Thickness)) {
        if (scroll.canScrollForward) drawRect(more)
    }
}

/** A [picture] that says no more than the words do: in a short window it leaves its room to them. */
@Composable
internal fun decoration(picture: @Composable () -> Unit): (@Composable () -> Unit)? =
    picture.takeIf { LocalEndOfWords.current == null }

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
    picture: (@Composable () -> Unit)?,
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
            if (picture != null) {
                Box(
                    modifier = Modifier.fillMaxWidth().height(pictureHeight()),
                    contentAlignment = Alignment.CenterStart,
                ) { picture() }
            }
            Text(
                text = heading,
                modifier = Modifier.semantics { heading() },
                style = MaterialTheme.typography.headlineSmall,
            )
            words()
            LocalEndOfWords.current?.invoke()
        }
        GoesOn(scroll)
    }
}

@Composable
private fun Actions(
    modifier: Modifier,
    actions: @Composable ColumnScope.() -> Unit,
) {
    // At the bottom also where they have the whole height, so that one more comes above the others.
    Column(modifier, Arrangement.spacedBy(8.dp, Alignment.Bottom), content = actions)
}

/** High enough for a line of the largest text there is, since the number is one. */
@Composable
private fun pictureHeight(): Dp {
    val largest = MaterialTheme.typography.displayLarge.fontSize
    return with(LocalDensity.current) { largest.toDp() } * LINE_WITH_ROOM
}
