package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.EndedPicture
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.decoration

/**
 * For [Ending.KeyNotFound]: what helps, and once the user asks for a new key, whether they mean it.
 *
 * There is no other code to scan or paste, since none helps before the key is there. If this one is too
 * old by then, the ending after that offers both.
 */
@Composable
internal fun KeyNotFoundScreen(
    step: Step.Over,
    pairer: Pairer,
) {
    if (step.isAsking) {
        NewKeyScreen(pairer)
        return
    }
    val words = step.ending.words()
    Page(
        heading = words.heading,
        picture = decoration { EndedPicture() },
        actions = {
            MainButton(stringResource(R.string.same_code), pairer::tryAgain)
            SecondButton(stringResource(R.string.new_key), { step.isAsking = true })
        },
    ) {
        Body(words.body)
        words.more?.let { Body(it) }
    }
}

/**
 * Asks once whether the user means it, and says what is lost.
 *
 * The button that does it stands above the one that does nothing, which comes up where the user has
 * just pressed to get here.
 */
@Composable
private fun NewKeyScreen(pairer: Pairer) {
    Page(
        heading = stringResource(R.string.new_key_heading),
        picture = decoration { EndedPicture() },
        actions = {
            MainButton(stringResource(R.string.new_key), { pairer.tryAgain(withNewKey = true) })
            SecondButton(stringResource(R.string.cancel), pairer::back)
        },
    ) {
        Body(stringResource(R.string.new_key_body))
        Body(stringResource(R.string.new_key_more))
    }
}
