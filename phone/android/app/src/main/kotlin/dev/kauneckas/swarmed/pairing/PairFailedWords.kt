package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.withHostVersion

/** The words for a pairing that the host ended, or that did not reach it. */
@Composable
internal fun PairFailed.words(afterNumber: Boolean): EndingWords =
    when (this) {
        is PairFailed.Used -> say(R.string.used_heading, R.string.used_body)
        is PairFailed.Expired -> say(R.string.expired_heading, R.string.expired_body)
        is PairFailed.Unanswered -> say(R.string.unanswered_heading, R.string.unanswered_body)
        is PairFailed.Refused -> say(R.string.refused_heading, R.string.refused_body)
        is PairFailed.Ended -> say(R.string.ended_heading, R.string.ended_body)
        is PairFailed.NotKnown -> say(R.string.not_known_heading, R.string.not_known_body)
        is PairFailed.VersionsDoNotFit -> words()
        is PairFailed.NotReached -> how.words().orYes(afterNumber)
        is PairFailed.TryAgain -> tryAgain().orYes(afterNumber)
        is PairFailed.Stopped -> stopped(afterNumber)
        is Broke -> say(R.string.broke_heading, stringResource(R.string.broke_body, place))
    }

@Composable
private fun PairFailed.VersionsDoNotFit.words(): EndingWords =
    when (older) {
        Side.App -> {
            say(
                R.string.app_too_old_heading,
                withHostVersion(
                    hostVersion,
                    with = R.string.app_too_old_body,
                    without = R.string.app_too_old_no_version_body,
                ),
            )
        }

        Side.Host -> {
            say(
                R.string.host_too_old_heading,
                withHostVersion(
                    hostVersion,
                    with = R.string.host_too_old_body,
                    without = R.string.host_too_old_no_version_body,
                ),
            )
        }
    }

@Composable
private fun Unreached.words(): EndingWords =
    when (this) {
        Unreached.Phone -> say(R.string.no_connection_heading, R.string.no_connection_body)
        Unreached.NoRelay -> say(R.string.no_relay_heading, R.string.no_relay_body)
        Unreached.RelayRefuses -> say(R.string.app_too_old_heading, R.string.relay_refuses_body)
        Unreached.NoAnswer -> say(R.string.no_answer_heading, R.string.no_answer_body)
        Unreached.Refused -> say(R.string.not_taken_heading, R.string.not_taken_body)
        Unreached.Silent -> say(R.string.silent_heading, R.string.silent_body)
    }

@Composable
private fun tryAgain(): EndingWords = say(R.string.try_again_heading, R.string.try_again_body)

@Composable
private fun stopped(afterNumber: Boolean): EndingWords =
    say(
        R.string.stopped_heading,
        if (afterNumber) R.string.stopped_after_number_body else R.string.stopped_body,
    )

/** After the number, trying again also finds out whether the yes was said meanwhile. */
@Composable
private fun EndingWords.orYes(afterNumber: Boolean): EndingWords =
    if (afterNumber) {
        EndingWords(heading, body, stringResource(R.string.yes_found_out))
    } else {
        this
    }
