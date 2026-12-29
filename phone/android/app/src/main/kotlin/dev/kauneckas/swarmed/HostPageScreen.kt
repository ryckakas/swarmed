package dev.kauneckas.swarmed

import android.view.View
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.toColorInt
import androidx.core.view.WindowCompat
import dev.kauneckas.swarmed.page.PageLook
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.Place
import kotlinx.coroutines.flow.MutableStateFlow

/**
 * The colour around [page], which is behind the system's bars, too: the page's own while it [isSeen],
 * as it may be dark on a phone that is light. Else it is the app's own, also around a page that has
 * not said which it has. The signs in the bars are dark or light to suit it.
 */
@Composable
internal fun colourAround(
    page: PageOnScreen?,
    isSeen: Boolean,
): Color {
    // From before the page is seen, so that its first frame has the colour already.
    val look by (page?.look ?: noLook).collectAsState()
    val pages = look?.background?.takeIf { isSeen }?.let { Color(it.toColorInt()) }
    return (pages ?: MaterialTheme.colorScheme.background).also { SignsOn(it) }
}

@Composable
private fun SignsOn(colour: Color) {
    val window = LocalActivity.current?.window ?: return
    val areDark = standsOutMore(BLACK, than = WHITE, on = colour.toArgb())
    // With each change of Android's settings the activity has them suit the system's own theme. It is
    // no LaunchedEffect, which would run only after the frame with the new colour is drawn.
    DisposableEffect(window, areDark, LocalConfiguration.current) {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = areDark
            isAppearanceLightNavigationBars = areDark
        }
        onDispose {}
    }
}

private fun standsOutMore(
    one: Int,
    than: Int,
    on: Int,
): Boolean = ColorUtils.calculateContrast(one, on) > ColorUtils.calculateContrast(than, on)

/**
 * A host's page, which fills all there is. It is there before it is seen, so that it can draw, also
 * behind the app's own screens, and while another host's page is shown over it. There it has neither
 * TalkBack nor the keyboard nor Back: what is typed is for the screen that the user sees. The colour
 * [around] it is behind it as well, where it has drawn nothing.
 */
@Composable
internal fun HostPageScreen(
    page: PageOnScreen,
    place: Place,
    around: Color,
) {
    val screen = LocalContext.current
    LaunchedEffect(page, screen) { page.run(screen) }
    // As soon as the screen is as it says, and for whichever WebView the page is in.
    SideEffect { page.isAt(place) }
    val inView by page.inView.collectAsState()
    inView?.let { key(it) { InView(it, place, around.toArgb()) } }
}

@Composable
private fun InView(
    now: PageOnScreen.InView,
    place: Place,
    background: Int,
) {
    val isSeen = place == Place.Seen
    // By this and not by their order, in which a WebView that moves is out of the window for a moment.
    val height = if (place == Place.Waits) 0f else 1f
    val calls by now.loads.speaking.collectAsState()
    val takesBack by (calls?.takesBack ?: never).collectAsState()
    // With nothing open in the page Back is the system's, which leaves the app.
    BackHandler(enabled = isSeen && takesBack) { calls?.back() }

    val fontScale = LocalConfiguration.current.fontScale
    AndroidView(
        factory = { now.view.view },
        // A WebView can paint its first frame over all of the window, the system's bars too.
        modifier = Modifier.zIndex(height).fillMaxSize().clipToBounds(),
        update = {
            // The colour is around the page that is shown, and the other gets its own as it is back.
            if (place != Place.Waits) now.view.looks(fontScale, background)
            it.importantForAccessibility = if (isSeen) READ_OUT else NOT_READ_OUT
            // One that has the focus loses it by this.
            it.isFocusable = isSeen
            it.isFocusableInTouchMode = isSeen
        },
    )
    val keyboard = LocalSoftwareKeyboardController.current
    // Only as it goes out of sight. Before that the keyboard may be open for another screen.
    DisposableEffect(isSeen) { onDispose { if (isSeen) keyboard?.hide() } }
}

private val never = MutableStateFlow(false)
private val noLook = MutableStateFlow<PageLook?>(null)
private const val BLACK = android.graphics.Color.BLACK
private const val WHITE = android.graphics.Color.WHITE
private const val READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
private const val NOT_READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
