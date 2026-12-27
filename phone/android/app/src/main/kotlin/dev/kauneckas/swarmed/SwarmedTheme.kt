package dev.kauneckas.swarmed

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.colorResource

/**
 * Swarmed's default palette over Material's colours, light or dark as the system is.
 *
 * The colours are resources, which Android picks by the system's setting: the window's background
 * needs them before the first screen is drawn, and so they are written down once.
 */
@Composable
fun SwarmedTheme(content: @Composable () -> Unit) {
    val material = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()
    MaterialTheme(
        colorScheme =
            material.copy(
                primary = colorResource(R.color.focus),
                onPrimary = colorResource(R.color.dusk),
                background = colorResource(R.color.dusk),
                onBackground = colorResource(R.color.text),
                surface = colorResource(R.color.panel),
                onSurface = colorResource(R.color.text),
                surfaceVariant = colorResource(R.color.raised),
                onSurfaceVariant = colorResource(R.color.muted),
                outline = colorResource(R.color.line),
                outlineVariant = colorResource(R.color.line),
            ),
        content = content,
    )
}
