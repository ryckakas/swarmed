package dev.kauneckas.swarmed

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.rust.Loaded

/**
 * The version of the app, and beside it that of the Rust in it. Both are there from the start, so
 * nothing moves when the second is filled in.
 */
@Composable
internal fun Versions(
    appVersion: String,
    rust: Loaded?,
    modifier: Modifier = Modifier,
) {
    val rustText =
        when (rust) {
            null -> stringResource(R.string.rust_loading)
            is Loaded.Ready -> stringResource(R.string.rust_version, rust.rust.version)
            is Loaded.Failed -> stringResource(R.string.rust_failed)
        }
    FlowRow(modifier = modifier, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Version(stringResource(R.string.app_version, appVersion))
        Version(rustText)
    }
}

@Composable
private fun Version(text: String) {
    Text(
        text = text,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
    )
}
