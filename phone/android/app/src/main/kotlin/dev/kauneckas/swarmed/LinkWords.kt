package dev.kauneckas.swarmed

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome

/** What is said of a link. */
internal class LinkWords(
    val state: String,
    val more: String = "",
    /** Whether the phone is at it. */
    val works: Boolean = false,
    val helps: Helps = Helps.Nothing,
)

/** What the user can do about a link that is not up. */
internal enum class Helps {
    /** The phone is at it, or has the link. */
    Nothing,

    /** What was in the way may be gone by now, and nothing else has the phone try again. */
    Trying,

    PairingAgain,
}

@Composable
internal fun Standing?.words(): LinkWords =
    when (this) {
        // Stopped lasts a moment: a pairing with the same host has taken the phone, and once that is
        // over the link is made anew.
        null, is Standing.Stopped -> {
            connecting("")
        }

        is Standing.Reaching -> {
            connecting(why?.words().orEmpty())
        }

        is Standing.Up -> {
            LinkWords(way.words(), welcome.words())
        }

        is Standing.Over -> {
            over(why)
        }

        is Broke -> {
            LinkWords(
                stringResource(R.string.broke_heading),
                stringResource(R.string.link_broke_body, place),
                helps = Helps.Trying,
            )
        }
    }

@Composable
private fun connecting(more: String) =
    LinkWords(stringResource(R.string.link_connecting), more, works = true)

@Composable
private fun Way.words(): String =
    when (this) {
        Way.Direct -> stringResource(R.string.link_direct)
        Way.Relay -> stringResource(R.string.link_relay)
    }

@Composable
private fun Welcome.words(): String =
    hostVersion(version)?.let { stringResource(R.string.link_version, it) }.orEmpty()

/** Why the last try failed, while the phone tries on. */
@Composable
private fun ReachFailed.words(): String =
    when (this) {
        is ReachFailed.NotPaired -> stringResource(R.string.link_not_paired_body)
        is ReachFailed.TryAgain -> stringResource(R.string.link_try_again)
        is ReachFailed.VersionsDoNotFit -> words()
        is ReachFailed.NotReached -> how.words()
    }

@Composable
private fun ReachFailed.VersionsDoNotFit.words(): String =
    when (older) {
        Side.App -> {
            withHostVersion(
                hostVersion,
                with = R.string.link_app_too_old,
                without = R.string.link_app_too_old_no_version,
            )
        }

        Side.Host -> {
            withHostVersion(
                hostVersion,
                with = R.string.link_host_too_old,
                without = R.string.link_host_too_old_no_version,
            )
        }
    }

@Composable
private fun Unreached.words(): String =
    when (this) {
        Unreached.Phone -> stringResource(R.string.link_no_connection)
        Unreached.NoRelay -> stringResource(R.string.link_no_relay)
        Unreached.RelayRefuses -> stringResource(R.string.link_relay_refuses)
        Unreached.NoAnswer -> stringResource(R.string.link_no_answer)
        Unreached.Refused -> stringResource(R.string.link_not_taken)
        Unreached.Silent -> stringResource(R.string.link_silent)
    }

/** The phone tries no more. */
@Composable
private fun over(why: ReachFailed): LinkWords =
    when (why) {
        is ReachFailed.NotPaired -> {
            LinkWords(
                stringResource(R.string.link_not_paired),
                why.words(),
                helps = Helps.PairingAgain,
            )
        }

        is ReachFailed.VersionsDoNotFit -> {
            val update =
                when (why.older) {
                    Side.App -> R.string.app_too_old_heading
                    Side.Host -> R.string.host_too_old_heading
                }
            LinkWords(stringResource(update), why.words(), helps = Helps.Trying)
        }

        is ReachFailed.TryAgain, is ReachFailed.NotReached -> {
            LinkWords(
                stringResource(R.string.link_given_up),
                stringResource(R.string.link_given_up_body),
                helps = Helps.PairingAgain,
            )
        }
    }
