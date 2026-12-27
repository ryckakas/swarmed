package dev.kauneckas.swarmed

import android.view.View
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import dev.kauneckas.swarmed.page.PageOnScreen
import kotlinx.coroutines.flow.MutableStateFlow

/** The host's page, which fills all there is. It is there before it [isSeen], so that it can draw. */
@Composable
internal fun HostPageScreen(
    page: PageOnScreen,
    isSeen: Boolean,
) {
    val screen = LocalContext.current
    LaunchedEffect(page, screen) { page.run(screen) }
    val inView by page.inView.collectAsState()
    inView?.let { key(it) { InView(it, isSeen) } }
}

@Composable
private fun InView(
    now: PageOnScreen.InView,
    isSeen: Boolean,
) {
    val calls by now.loads.speaking.collectAsState()
    val takesBack by (calls?.takesBack ?: never).collectAsState()
    // With nothing open in the page Back is the system's, which leaves the app.
    BackHandler(enabled = isSeen && takesBack) { calls?.back() }

    val fontScale = LocalConfiguration.current.fontScale
    val background = MaterialTheme.colorScheme.background.toArgb()
    AndroidView(
        factory = { now.view.view },
        // A WebView can paint its first frame over all of the window, the system's bars too.
        modifier = Modifier.fillMaxSize().clipToBounds(),
        update = {
            now.view.looks(fontScale, background)
            it.importantForAccessibility = if (isSeen) READ_OUT else NOT_READ_OUT
        },
    )
}

private val never = MutableStateFlow(false)
private const val READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
private const val NOT_READ_OUT = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
