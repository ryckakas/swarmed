package dev.kauneckas.swarmed.share

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.Line
import dev.kauneckas.swarmed.LineButton
import dev.kauneckas.swarmed.LocalEndOfWords
import dev.kauneckas.swarmed.R

/** That a share waits, and where that [leads]. It stays until the share is placed or dropped. */
@Composable
internal fun ShareLine(
    leads: LeadsToShare,
    colour: Color = MaterialTheme.colorScheme.primary,
    isEnabled: Boolean = true,
) {
    Line(stringResource(R.string.share_line), Modifier.fillMaxWidth()) {
        LineButton(stringResource(leads.words), leads.opens, colour, isEnabled)
    }
}

/**
 * The app's own [screen], below the line on a share that waits. In a short window the line would take the
 * room in which the screen begins to say what it is about: there it follows its words, as the versions do.
 */
@Composable
internal fun BelowShareLine(
    shares: Shares,
    screen: @Composable () -> Unit,
) {
    val waiting by shares.waiting.collectAsState()
    val end = LocalEndOfWords.current
    val line =
        @Composable { ShareLine(LeadsToShare(R.string.share_more, shares.desk::opens)) }
    when {
        waiting.first == null -> {
            screen()
        }

        end != null -> {
            val both =
                @Composable {
                    line()
                    end()
                }
            CompositionLocalProvider(LocalEndOfWords provides both, content = screen)
        }

        else -> {
            Column {
                line()
                Box(Modifier.weight(1f)) { screen() }
            }
        }
    }
}
