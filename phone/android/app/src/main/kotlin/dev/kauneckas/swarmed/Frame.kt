package dev.kauneckas.swarmed

import android.content.res.Configuration
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.rust.Loaded

/** An upright window with room for fewer lines of text than this is a short one. */
private const val LINES_OF_A_SHORT_WINDOW = 16

/** What a [Page] shows after its words in a short window, or null where the window is not short. */
internal val LocalEndOfWords = compositionLocalOf<(@Composable () -> Unit)?> { null }

/** The app's own version, for the words that say it beside a host's. */
internal val LocalAppVersion = compositionLocalOf { "" }

/**
 * What every [Page] stands in: over the versions, which stay in their place through all of them.
 *
 * In a short window, such as that of a small phone with the largest text, the versions would take
 * the room in which a page begins to say what it is about. There they are the end of its words.
 */
@Composable
internal fun Frame(
    appVersion: String,
    rust: Loaded?,
    page: @Composable () -> Unit,
) {
    val versions = @Composable { Versions(appVersion, rust) }
    val short = isShort()
    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(modifier = Modifier.safeDrawingPadding()) {
            Box(modifier = Modifier.weight(1f)) {
                CompositionLocalProvider(
                    LocalEndOfWords provides versions.takeIf { short },
                    LocalAppVersion provides appVersion,
                    content = page,
                )
            }
            if (!short) {
                Box(Modifier.fillMaxWidth().padding(horizontal = PAGE_SIDE, vertical = 8.dp)) {
                    versions()
                }
            }
        }
    }
}

/**
 * What a host's page stands in: all of the window but for what the system needs and the keyboard
 * takes, which has the colour [around] the page. The page says itself what it has to say, so the
 * app's versions are not beside it.
 *
 * What the app has [above] the page is within the same room, so that the page begins right under it and
 * keeps no room for the system's bar a second time.
 */
@Composable
internal fun PageFrame(
    around: Color,
    above: @Composable () -> Unit = {},
    page: @Composable () -> Unit,
) {
    Surface(modifier = Modifier.fillMaxSize(), color = around) {
        Column(modifier = Modifier.safeDrawingPadding()) {
            above()
            Box(modifier = Modifier.fillMaxWidth().weight(1f)) { page() }
        }
    }
}

/** Not by the height that is left, which the keyboard changes while somebody types. */
@Composable
internal fun isOnItsSide(): Boolean =
    LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE

/** Not on its side, where the words have the whole height beside the buttons. */
@Composable
private fun isShort(): Boolean {
    val height = LocalWindowInfo.current.containerSize.height
    val line =
        with(LocalDensity.current) {
            MaterialTheme.typography.bodyLarge.lineHeight
                .toPx()
        }
    return !isOnItsSide() && height < line * LINES_OF_A_SHORT_WINDOW
}
