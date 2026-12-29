package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.LinkWords
import dev.kauneckas.swarmed.R

/** One or the other needs the most lines, by where the lines break. */
private val LONGEST = listOf(R.string.key_unreadable, R.string.page_not_kept)

/**
 * How a host stands, as its row says it. That is one thing: what is the matter with the link, or else
 * which of the two has to be updated, or else the host's version.
 */
internal sealed interface RowStands {
    /**
     * With what is said of the link to it, by which the row says why it is not connected, and with what
     * the host says of its version over that link.
     */
    class Shown(
        val words: LinkWords?,
        val fits: HostFits?,
    ) : RowStands

    /** With what the host last said of its version. */
    class Paired(
        val fits: HostFits?,
    ) : RowStands

    data object Opens : RowStands

    data object NotPaired : RowStands
}

@Composable
internal fun RowStands.said(): String =
    when (this) {
        is RowStands.Shown -> {
            val why = words?.takeIf { it.said == null }?.state ?: fits?.whileUp()
            if (why == null) stringResource(R.string.host_shown) else shownBut(why)
        }

        is RowStands.Paired -> {
            val what = fits?.asLastHeard()
            if (what == null) {
                stringResource(R.string.host_paired)
            } else {
                stringResource(R.string.host_paired_what, what)
            }
        }

        is RowStands.Opens -> {
            stringResource(R.string.host_opens)
        }

        is RowStands.NotPaired -> {
            stringResource(R.string.host_not_paired)
        }
    }

@Composable
private fun shownBut(why: String) = stringResource(R.string.host_shown_why, why)

/**
 * It has the room of the longest there is, which is two lines on most phones and more with large text.
 * So nothing moves as a link comes and goes. Every row has it, since any may become the one that is
 * shown while the list is open, such as after the other was unpaired.
 */
@Composable
internal fun HowItStands(state: String) {
    Box {
        for (why in LONGEST) StateLine(shownBut(stringResource(why)), Modifier.alpha(0f))
        StateLine(state)
    }
}

@Composable
private fun StateLine(
    text: String,
    modifier: Modifier = Modifier,
) {
    Text(
        text = text,
        modifier = modifier,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
    )
}
