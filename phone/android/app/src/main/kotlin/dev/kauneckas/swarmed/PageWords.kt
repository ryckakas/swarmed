package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.integerResource
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Welcome

/**
 * Why a host's page is not there to be seen, or null where it is, or where it comes. The link to the
 * host is [link].
 */
@Composable
internal fun PageStands?.missing(link: Standing?): LinkWords? =
    when (this) {
        null, is PageStands.Seen, is PageStands.Comes -> null
        is PageStands.Unfit -> why.words()
        is PageStands.Not -> words((link as? Standing.Up)?.welcome)
    }

@Composable
private fun Misfit.words(): LinkWords {
    val has =
        when (this) {
            Misfit.None -> stringResource(R.string.webview_none)
            Misfit.Unreadable -> stringResource(R.string.webview_unreadable)
            is Misfit.Old -> stringResource(R.string.webview_has, version)
            is Misfit.Lacks -> stringResource(R.string.webview_lacks, version)
        }
    val state = if (this is Misfit.Old) R.string.webview_old else R.string.webview_unfit
    val lowest = integerResource(R.integer.lowest_webview)
    return triable(state, stringResource(R.string.webview_body, lowest, has))
}

@Composable
private fun PageStands.Not.words(host: Welcome?): LinkWords =
    when (this) {
        PageStands.Not.NotShutOff -> {
            triable(R.string.page_kept_shut, stringResource(R.string.page_kept_shut_body))
        }

        PageStands.Not.Unsettled -> {
            triable(R.string.page_unsettled, stringResource(R.string.page_unsettled_body))
        }

        PageStands.Not.NotKept -> {
            triable(R.string.page_not_kept, stringResource(R.string.page_not_kept_body))
        }

        PageStands.Not.DrawsNothing -> {
            triable(R.string.page_draws_nothing, stringResource(R.string.page_draws_nothing_body))
        }

        PageStands.Not.KeepsEnding -> {
            triable(R.string.page_keeps_ending, stringResource(R.string.page_keeps_ending_body))
        }

        // One that names a page and does not hand it out whole may do so the next time.
        PageStands.Not.NoPage -> {
            val none = stringResource(R.string.page_none_body)
            toUpdate(Side.Host, none, if (host?.ui == null) Helps.Nothing else Helps.Trying)
        }

        PageStands.Not.HostTooOld -> {
            toUpdate(Side.Host, versionsDoNotFit(Side.Host, host?.version.orEmpty()))
        }

        PageStands.Not.AppTooOld -> {
            toUpdate(Side.App, versionsDoNotFit(Side.App, host?.version.orEmpty()))
        }
    }

@Composable
private fun triable(
    state: Int,
    more: String,
) = LinkWords(stringResource(state), listOf(more), helps = Helps.Trying)

/** Mostly only an update mends it, and then the page comes by itself. */
@Composable
private fun toUpdate(
    side: Side,
    why: String,
    helps: Helps = Helps.Nothing,
) = LinkWords(
    state = stringResource(side.toUpdate()),
    more = listOf(why, stringResource(side.howToUpdate())),
    helps = helps,
    saysUpdate = true,
)
