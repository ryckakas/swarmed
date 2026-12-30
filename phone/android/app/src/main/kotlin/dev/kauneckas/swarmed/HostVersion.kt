package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.rust.Side

/**
 * The three numbers that the version begins with which a host [said] it has, or null if it begins
 * otherwise.
 *
 * Whoever makes a code chooses what its host says, and it stands in a sentence of the app's own,
 * under a heading such as "Update this app". There an address after the numbers would read as the
 * app's advice.
 */
internal fun hostVersion(said: String): String? = numbers.matchAt(said, 0)?.value

/** Not `\d`, which on Android is a digit of any script. */
private val numbers = Regex("""[0-9]{1,5}(\.[0-9]{1,5}){2}(?![0-9])""")

/** The app's own version as it is said beside a host's: without what a build adds to the numbers. */
@Composable
internal fun appVersion(): String = LocalAppVersion.current.let { hostVersion(it) ?: it }

/** That the versions of the two sides do not fit: the app's, and the one that the host [said]. */
@Composable
internal fun versionsDoNotFit(
    older: Side,
    said: String,
): String {
    val host = hostVersion(said)
    return when (older) {
        Side.App if host != null -> stringResource(R.string.app_too_old, host, appVersion())
        Side.App -> stringResource(R.string.app_too_old_no_version, appVersion())
        Side.Host if host != null -> stringResource(R.string.host_too_old, host, appVersion())
        Side.Host -> stringResource(R.string.host_too_old_no_version, appVersion())
    }
}

/** What to do about it, which is the first thing to be said. */
internal fun Side.toUpdate(): Int =
    when (this) {
        Side.App -> R.string.app_too_old_heading
        Side.Host -> R.string.host_too_old_heading
    }

/** How that is done, for a user who has never done it. */
internal fun Side.howToUpdate(): Int =
    when (this) {
        Side.App -> R.string.update_app_how
        Side.Host -> R.string.update_host_how
    }
