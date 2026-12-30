package dev.kauneckas.swarmed

import android.text.format.DateUtils
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached

/** Why the last try failed, while the phone tries on. The host [answered] last at this time. */
@Composable
internal fun ReachFailed.words(answered: Long?): LinkWords =
    when (this) {
        is ReachFailed.NotReached -> how.words(answered)

        is ReachFailed.TryAgain -> tried(R.string.try_again_heading, R.string.link_try_again_do)

        // These two end the link.
        is ReachFailed.NotPaired -> atTheEnd(Stands.Paired)

        is ReachFailed.VersionsDoNotFit -> atTheEnd(Stands.Paired)
    }

/**
 * Whether this link may be missing only because somebody has to sign in to the network first. What a
 * host or a relay has said got through.
 */
internal fun Standing?.maySignIn(): Boolean =
    when ((this as? Standing.Reaching)?.why) {
        null -> this is Standing.Reaching

        ReachFailed.NotReached(Unreached.Phone),
        ReachFailed.NotReached(Unreached.NoRelay),
        ReachFailed.NotReached(Unreached.NoAnswer),
        -> true

        else -> false
    }

@Composable
private fun Unreached.words(answered: Long?): LinkWords =
    when (this) {
        Unreached.Phone -> {
            tried(
                R.string.no_connection_heading,
                R.string.link_no_connection_why,
                R.string.link_no_connection_do,
            )
        }

        Unreached.NoRelay -> {
            tried(R.string.no_relay_heading, R.string.no_relay_why, R.string.link_no_relay_do)
        }

        Unreached.RelayRefuses -> {
            relayRefuses()
        }

        Unreached.NoAnswer -> {
            noAnswer(answered)
        }

        Unreached.Refused -> {
            tried(
                R.string.not_taken_heading,
                R.string.link_not_taken_why,
                R.string.link_not_taken_do,
            )
        }

        Unreached.Silent -> {
            tried(R.string.silent_heading, R.string.link_silent_why, R.string.link_silent_do)
        }
    }

@Composable
private fun tried(
    state: Int,
    vararg more: Int,
) = LinkWords(stringResource(state), paragraphs(*more), works = true, helps = Helps.Trying)

@Composable
private fun relayRefuses() =
    LinkWords(
        state = stringResource(R.string.app_too_old_heading),
        more =
            listOf(
                stringResource(R.string.relay_refuses_why, appVersion()),
                stringResource(R.string.link_relay_refuses_do),
            ),
        works = true,
        helps = Helps.Trying,
        saysUpdate = true,
    )

@Composable
private fun noAnswer(answered: Long?): LinkWords {
    val why = paragraphs(R.string.link_no_answer_why, R.string.link_no_answer_do)
    return LinkWords(
        state = stringResource(R.string.link_no_answer),
        more = listOfNotNull(answered?.let { lastAnswered(it) }) + why,
        works = true,
        helps = Helps.Trying,
    )
}

/** In the way that the phone writes a time, and with the day unless it is today. */
@Composable
internal fun lastAnswered(at: Long): String {
    val day = DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH
    val isToday = DateUtils.isToday(at)
    val how = DateUtils.FORMAT_SHOW_TIME or (if (isToday) 0 else day)
    val time = DateUtils.formatDateTime(LocalContext.current, at, how)
    return stringResource(
        if (isToday) R.string.link_answered_at else R.string.link_answered_on,
        time,
    )
}

/** The phone tries no more. How the host [stands] says what the app has deleted of it. */
@Composable
internal fun ReachFailed.atTheEnd(stands: Stands): LinkWords =
    when (this) {
        is ReachFailed.NotPaired -> {
            LinkWords(
                state = stringResource(R.string.link_not_paired),
                more = forgotten(stands),
                helps = Helps.PairingAgain,
            )
        }

        is ReachFailed.VersionsDoNotFit -> {
            LinkWords(
                state = stringResource(older.toUpdate()),
                more =
                    listOf(
                        versionsDoNotFit(older, hostVersion),
                        stringResource(older.howToUpdate()),
                        older.afterTheUpdate(),
                    ),
                helps = Helps.Trying,
                saysUpdate = true,
            )
        }

        is ReachFailed.TryAgain, is ReachFailed.NotReached -> {
            LinkWords(
                state = stringResource(R.string.link_given_up),
                more = paragraphs(R.string.link_given_up_body),
                helps = Helps.PairingAgain,
            )
        }
    }

@Composable
private fun forgotten(stands: Stands): List<String> =
    when (stands) {
        // For a moment, or for as long as the phone's disk is full.
        Stands.Paired -> {
            paragraphs(R.string.link_not_paired_yet_why, R.string.link_not_paired_yet_do)
        }

        Stands.NotPaired -> {
            paragraphs(R.string.link_not_paired_why, R.string.link_not_paired_do)
        }

        Stands.AskedAnew -> {
            paragraphs(R.string.link_not_paired_but_asked_why, R.string.link_not_paired_do)
        }
    }

@Composable
private fun Side.afterTheUpdate(): String =
    when (this) {
        Side.App -> stringResource(R.string.link_app_too_old_do)
        Side.Host -> stringResource(R.string.link_host_too_old_do)
    }
