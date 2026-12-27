package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource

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

/** The sentence [with] the version that a host [said] it has, or the one [without] if it said none. */
@Composable
internal fun withHostVersion(
    said: String,
    with: Int,
    without: Int,
): String =
    when (val version = hostVersion(said)) {
        null -> stringResource(without)
        else -> stringResource(with, version)
    }
