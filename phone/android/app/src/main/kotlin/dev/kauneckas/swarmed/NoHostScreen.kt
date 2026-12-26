package dev.kauneckas.swarmed

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.rust.Loaded

/** What the app shows as long as it is paired with no host. [rust] is null while it loads. */
@Composable
fun NoHostScreen(
    appVersion: String,
    rust: Loaded?,
) {
    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(modifier = Modifier.safeDrawingPadding().padding(24.dp)) {
            NoHost(modifier = Modifier.weight(1f).fillMaxWidth())
            Versions(appVersion = appVersion, rust = rust)
        }
    }
}

@Composable
private fun NoHost(modifier: Modifier) {
    Column(
        // Scrolls, since large text on a small phone held sideways does not fit.
        modifier = modifier.verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = stringResource(R.string.no_host_heading),
            modifier = Modifier.semantics { heading() },
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Text(
            text = stringResource(R.string.no_host_body),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
        )
    }
}

/**
 * The version of the app and of the Rust in it, on either side of the middle: so neither moves when
 * the other is filled in or is longer.
 */
@Composable
private fun Versions(
    appVersion: String,
    rust: Loaded?,
) {
    val rustText =
        when (rust) {
            null -> stringResource(R.string.rust_loading)
            is Loaded.Ready -> stringResource(R.string.rust_version, rust.rust.version)
            is Loaded.Failed -> stringResource(R.string.rust_failed)
        }
    Row(
        modifier = Modifier.fillMaxWidth().padding(top = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        val half = Modifier.weight(1f)
        Version(stringResource(R.string.app_version, appVersion), half, TextAlign.End)
        Version("\u00b7", Modifier.clearAndSetSemantics {}, TextAlign.Center)
        Version(rustText, half, TextAlign.Start)
    }
}

@Composable
private fun Version(
    text: String,
    modifier: Modifier,
    align: TextAlign,
) {
    Text(
        text = text,
        modifier = modifier,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        textAlign = align,
    )
}
