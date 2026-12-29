package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.InWords
import dev.kauneckas.swarmed.LinkWords
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.amongWords
import dev.kauneckas.swarmed.appVersion
import dev.kauneckas.swarmed.hostVersion
import dev.kauneckas.swarmed.hosts.HostSaid
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.howToUpdate
import dev.kauneckas.swarmed.lastAnswered
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.shownHostName
import dev.kauneckas.swarmed.toUpdate

/**
 * What a host [said] of its version, and which of the two has to be updated by that.
 *
 * - **Which one is worked out as somebody looks,** and stored nowhere. So it is right once either of the
 *   two was updated, also before they meet again.
 * - **Of a host that is not connected nothing is said but what it said last.** It may have been updated
 *   since, and only the next link will tell.
 */
internal class HostFits(
    val said: HostSaid,
    val fit: Fit,
)

/** Null for a host that never said anything of its version to this app. */
@Composable
internal fun HostList.fits(said: HostSaid?): HostFits? =
    remember(this, said) { said?.let { HostFits(it, fit(it.speaks)) } }

/**
 * Null as well for one that is longer than the row has room for ([HowItStands]). No Swarmed has such a
 * version, but a host may say anything, and no row is to become higher by it.
 */
private fun HostFits.shortVersion(): String? =
    hostVersion(said.version)?.takeIf { it.length <= LONGEST_VERSION }

private const val LONGEST_VERSION = "99.99.999".length

/** For the row of a host whose link is up, or null if there is nothing to say of it. */
@Composable
internal fun HostFits.whileUp(): String? =
    when (fit) {
        is Fit.Fits, is Broke -> {
            shortVersion()?.let { stringResource(R.string.row_version, it) }
        }

        is Fit.Behind -> {
            when (fit.older) {
                Side.App -> stringResource(R.string.row_app_behind)
                Side.Host -> stringResource(R.string.row_host_behind)
            }
        }

        is Fit.Apart -> {
            stringResource(fit.older.toUpdate())
        }
    }

/** For the row of a host that is not shown, or null if there is nothing to say of it. */
@Composable
internal fun HostFits.asLastHeard(): String? =
    when (fit) {
        is Fit.Fits, is Broke -> {
            shortVersion()?.let { stringResource(R.string.row_version_last, it) }
        }

        is Fit.Behind -> {
            when (fit.older) {
                Side.App -> stringResource(R.string.app_behind_heading)
                Side.Host -> stringResource(R.string.row_host_was_behind)
            }
        }

        is Fit.Apart -> {
            when (fit.older) {
                Side.App -> stringResource(R.string.app_too_old_heading)
                Side.Host -> stringResource(R.string.row_host_was_too_old)
            }
        }
    }

/**
 * That one of the two has to be updated, why, and how that is done. Nothing at all where neither has to
 * be, and nothing that the [link]'s own words say, if there are any.
 */
@Composable
internal fun ToUpdate(
    host: KnownHost,
    list: HostList,
    link: LinkWords?,
) {
    val isUp = link?.said != null
    val fits = list.fits(link?.said ?: host.said)
    val why = fits?.takeUnless { link?.saysUpdate == true }?.why(isUp)
    if (fits == null || why == null) return
    val then =
        if (isUp) {
            listOf(stringResource(R.string.app_is_version, appVersion()))
        } else {
            listOfNotNull(host.reached?.let { lastAnswered(it) }, fits.versionsThen())
        }
    val more = listOf(why.reason) + then + stringResource(why.older.howToUpdate())
    InWords(why.heading, more - link?.more.orEmpty().toSet())
}

private class Why(
    val older: Side,
    val heading: String,
    val reason: String,
)

/** Null if neither has to be updated. */
@Composable
private fun HostFits.why(isUp: Boolean): Why? =
    when (fit) {
        is Fit.Fits, is Broke -> {
            null
        }

        is Fit.Behind -> {
            when (fit.older) {
                Side.App -> {
                    val why = if (isUp) R.string.app_behind else R.string.app_was_behind
                    fit.older.why(R.string.app_behind_heading, why)
                }

                Side.Host -> {
                    val why = if (isUp) R.string.host_behind else R.string.host_was_behind
                    fit.older.why(R.string.host_behind_heading, why)
                }
            }
        }

        is Fit.Apart -> {
            when (fit.older) {
                Side.App -> fit.older.why(fit.older.toUpdate(), R.string.app_was_too_old)
                Side.Host -> fit.older.why(fit.older.toUpdate(), R.string.host_was_too_old)
            }
        }
    }

@Composable
private fun Side.why(
    heading: Int,
    reason: Int,
) = Why(this, stringResource(heading), stringResource(reason))

/** The host's when it was last heard, if it named one, and the app's own. */
@Composable
private fun HostFits.versionsThen(): String {
    val host = hostVersion(said.version)
    return if (host == null) {
        stringResource(R.string.app_is_version, appVersion())
    } else {
        stringResource(R.string.versions_then, host, appVersion())
    }
}

/**
 * What the page of the [host] says that a newer app would add, in its own [entries]. They are another
 * computer's words: the sentence says whose, and none of them can be more than words
 * ([plainLines][dev.kauneckas.swarmed.page.plainLines]).
 *
 * It is no live region, and there is nothing to press.
 */
@Composable
internal fun NewerLine(
    host: KnownHost,
    entries: List<String>,
) {
    if (entries.isEmpty()) return
    val all = entries.map { amongWords(it) }.joinToString(", ")
    Text(
        text = stringResource(R.string.host_newer_adds, shownHostName(host.name), all),
        modifier = Modifier.padding(top = 8.dp),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
    )
}
