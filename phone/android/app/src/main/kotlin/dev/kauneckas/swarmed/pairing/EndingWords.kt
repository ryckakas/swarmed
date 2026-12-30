package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.R

/** What the screen of an ending says. */
internal class EndingWords(
    val heading: String,
    val body: String,
    /** What helps when the first does not, or what else is to know. */
    val more: String? = null,
)

/**
 * The words for each ending. No `when` here has an `else`, so that an ending without words does not
 * compile. None that leaves the same code to be tried says that the code is bad.
 */
@Composable
internal fun Ending.words(): EndingWords =
    when (this) {
        is Ending.NotPaired -> why.words(afterNumber)
        is Ending.KeyNotKept -> keyNotKept()
        is Ending.KeyNotFound -> keyNotFound()
        is Ending.YesNotKept -> say(R.string.yes_not_kept_heading, R.string.yes_not_kept_body)
        is Ending.BadCode -> words()
        is Ending.NothingPasted -> words()
        is Ending.NoScan -> words()
    }

@Composable
private fun keyNotKept(): EndingWords =
    EndingWords(
        heading = stringResource(R.string.key_not_kept_heading),
        body = stringResource(R.string.key_not_kept_body),
        more = stringResource(R.string.key_not_kept_more),
    )

@Composable
private fun keyNotFound(): EndingWords =
    EndingWords(
        heading = stringResource(R.string.key_not_found_heading),
        body = stringResource(R.string.key_not_found_body),
        more = stringResource(R.string.key_not_found_more),
    )

@Composable
private fun Ending.BadCode.words(): EndingWords =
    when (this) {
        Ending.BadCode.Newer -> say(R.string.code_newer_heading, R.string.code_newer_body)
        Ending.BadCode.ForBrowser -> say(R.string.code_browser_heading, R.string.code_browser_body)
        Ending.BadCode.NotOne -> say(R.string.code_none_heading, R.string.code_none_body)
    }

@Composable
private fun Ending.NothingPasted.words(): EndingWords =
    when (this) {
        Ending.NothingPasted.Empty -> {
            say(R.string.paste_empty_heading, R.string.paste_empty_body)
        }

        Ending.NothingPasted.NoText -> {
            say(R.string.paste_no_text_heading, R.string.paste_no_text_body)
        }
    }

@Composable
private fun Ending.NoScan.words(): EndingWords =
    when (this) {
        is Ending.NoScan.DidNotCome -> {
            say(R.string.no_scanner_heading, R.string.no_scanner_body)
        }

        is Ending.NoScan.NoPlayServices -> {
            say(R.string.no_play_heading, R.string.no_play_body)
        }

        is Ending.NoScan.NoCamera -> {
            say(R.string.no_camera_heading, R.string.no_camera_body)
        }

        is Ending.NoScan.Failed -> {
            say(R.string.scan_failed_heading, stringResource(R.string.scan_failed_body, number))
        }
    }

@Composable
internal fun say(
    heading: Int,
    body: Int,
): EndingWords = say(heading, stringResource(body))

@Composable
internal fun say(
    heading: Int,
    body: String,
): EndingWords = EndingWords(stringResource(heading), body)
