package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.integerResource
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.page.Misfit
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.rust.Standing

/**
 * What is said of a host's page that is not to be seen, or null where only the link to the host, which
 * is [link], has something to say.
 */
@Composable
internal fun PageStands?.words(link: Standing?): LinkWords? =
    when (this) {
        null, is PageStands.Seen -> null
        is PageStands.Comes -> if (link is Standing.Up) comes(link) else null
        is PageStands.Unfit -> why.words()
        is PageStands.Not -> words()
    }

/** The link is up, which is still the first thing to be said. */
@Composable
private fun comes(link: Standing.Up): LinkWords {
    val said = link.words()
    val more = listOf(said.more, stringResource(R.string.page_comes)).filter { it.isNotEmpty() }
    return LinkWords(said.state, more.joinToString(" "), works = true)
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
private fun PageStands.Not.words(): LinkWords =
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

        // An update mends these, and then the page comes by itself.
        PageStands.Not.NoPage -> {
            told(R.string.host_too_old_heading, R.string.page_none_body)
        }

        PageStands.Not.HostTooOld -> {
            told(R.string.host_too_old_heading, R.string.link_host_too_old_no_version)
        }

        PageStands.Not.AppTooOld -> {
            told(R.string.app_too_old_heading, R.string.link_app_too_old_no_version)
        }
    }

@Composable
private fun triable(
    state: Int,
    more: String,
) = LinkWords(stringResource(state), more, helps = Helps.Trying)

@Composable
private fun told(
    state: Int,
    more: Int,
) = LinkWords(stringResource(state), stringResource(more))
