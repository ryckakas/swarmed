package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.hosts.HostSaid
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.said
import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way

/** What the app's own screen says of a host. */
internal class LinkWords(
    /** What is the case. */
    val state: String,
    /** Where that may come from, and then what to do about it, each a paragraph. */
    val more: List<String> = emptyList(),
    /** Whether the phone is at it. */
    val works: Boolean = false,
    val helps: Helps = Helps.Nothing,
    /**
     * What the host has said of its version, where there is a link and the page is there or comes. So
     * [state] says that nothing is amiss then, and in any other case what is.
     */
    val said: HostSaid? = null,
    /** Whether [state] says already that one of the two has to be updated. */
    val saysUpdate: Boolean = false,
)

/** What the user can do here about a host whose page they do not see. */
internal enum class Helps {
    /** There is a link, or the phone is at its first try, or there is no network to try over. */
    Nothing,

    /** What was in the way may be gone by now, and the next try by itself may take a while. */
    Trying,

    PairingAgain,
}

/**
 * What is said of a host by what is known of the link to it, of the phone's [network] and of the
 * host's [page].
 *
 * - **First what the host itself has said,** which nothing else changes: that the phone is not paired
 *   any more, or that the versions do not fit.
 * - **Then why its page cannot be seen,** since a link would not mend that.
 * - **Then that the phone is offline,** which Android knows before any try has failed.
 * - **Why a try failed only after a while,** as the next one often does not.
 *
 * Never more is said than is known: where no relay was reached, nothing is said of the host.
 */
@Composable
internal fun Shown.OnHost.words(
    network: Network,
    page: PageBehind,
): LinkWords {
    val now by link.collectAsState()
    val answered by answered.collectAsState()
    val over = (now as? Standing.Over)?.why
    val why = (now as? Standing.Reaching)?.why?.takeIf { page.sight.saysWhy }
    val missing = page.stands.missing(now)
    return when {
        over != null -> over.atTheEnd(host.stands)
        missing != null -> missing
        network == Network.None -> offline()
        network.wantsSignIn() && page.sight.saysWhy && now.maySignIn() -> signIn()
        why != null -> why.words(answered)
        else -> now.words(comes = page.stands == PageStands.Comes)
    }
}

@Composable
private fun Standing?.words(comes: Boolean): LinkWords =
    when (this) {
        is Standing.Up -> up(comes)

        is Broke -> broke()

        // Stopped lasts a moment: a pairing with the same host has taken the phone, and once that is
        // over the link is made anew.
        null, is Standing.Reaching, is Standing.Stopped, is Standing.Over -> connecting()
    }

/** Of the host whose key the phone cannot read, which has no link. */
@Composable
internal fun keyUnreadable() =
    LinkWords(
        state = stringResource(R.string.key_unreadable),
        more = paragraphs(R.string.key_unreadable_body),
        helps = Helps.Trying,
    )

@Composable
private fun connecting() = LinkWords(stringResource(R.string.link_connecting), works = true)

/** The link is still the first thing to be said while the page [comes]. */
@Composable
private fun Standing.Up.up(comes: Boolean): LinkWords {
    val runs = hostVersion(welcome.version)?.let { stringResource(R.string.link_version, it) }
    val loads = stringResource(R.string.page_comes).takeIf { comes }
    val state =
        when (way) {
            Way.Direct -> R.string.link_direct
            Way.Relay -> R.string.link_relay
        }
    val more = listOfNotNull(runs, loads)
    return LinkWords(stringResource(state), more, works = comes, said = welcome.said())
}

@Composable
private fun Broke.broke() =
    LinkWords(
        state = stringResource(R.string.broke_heading),
        more =
            listOf(
                stringResource(R.string.link_broke_why, place),
                stringResource(R.string.link_broke_do),
            ),
        helps = Helps.Trying,
    )

/** Nothing runs until there is a network again, and pressing something here would not help. */
@Composable
private fun offline() =
    LinkWords(
        state = stringResource(R.string.link_offline),
        more = paragraphs(R.string.link_offline_why, R.string.link_offline_do),
    )

@Composable
private fun signIn() =
    LinkWords(
        state = stringResource(R.string.link_sign_in),
        more = paragraphs(R.string.link_sign_in_why, R.string.link_sign_in_do),
        works = true,
        helps = Helps.Trying,
    )

private fun Network.wantsSignIn(): Boolean = this is Network.There && wantsSignIn

@Composable
internal fun paragraphs(vararg each: Int): List<String> = each.map { stringResource(it) }
