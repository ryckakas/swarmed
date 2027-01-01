package dev.kauneckas.swarmed.share

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.QuietButton
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.WorkingPicture
import dev.kauneckas.swarmed.hosts.Shown

/** While images are read, over the app that shares them. It says nothing of a host or of the images. */
@Composable
internal fun TakingScreen(onStop: () -> Unit) {
    Page(
        heading = stringResource(R.string.share_taking_heading),
        picture = { WorkingPicture() },
        actions = { SecondButton(stringResource(R.string.stop), onStop) },
    ) {
        Body(stringResource(R.string.share_taking_body))
    }
}

/**
 * What the app itself has to say or to ask about a share. It never says that it was the user who shared
 * something: another app can do that by itself, and then this is where they notice.
 */
@Composable
internal fun ShareScreen(
    shows: ShareShows,
    shares: Shares,
    /** Why it is not placed yet, and what helps. */
    why: String,
) {
    when (shows) {
        is ShareShows.Lost -> {
            ToKnow(R.string.share_lost_heading, shares::knowsLost) {
                Body(stringResource(R.string.share_lost_body))
            }
        }

        is ShareShows.Over -> {
            OverScreen(shows.said, shares::knows)
        }

        is ShareShows.Asks -> {
            AsksScreen(shows, shares)
        }

        is ShareShows.Waits -> {
            WaitsScreen(shows.share, shares, why)
        }
    }
}

@Composable
private fun OverScreen(
    said: Said,
    onKnown: () -> Unit,
) {
    val heading =
        when (said.became) {
            Said.Became.Kept -> R.string.share_not_all_heading
            Said.Became.Nothing -> R.string.share_nothing_heading
            Said.Became.NotKept -> R.string.share_not_kept_heading
        }
    val isOfNoUse = said.became == Said.Became.Nothing && said.missed.isNoneOfIt
    ToKnow(heading, onKnown) {
        if (isOfNoUse) Body(stringResource(R.string.share_nothing_body))
        if (said.became == Said.Became.NotKept) Body(stringResource(R.string.share_not_kept_body))
        MissedLines(said.missed)
    }
}

/** What goes once the user has read it. Back says the same as the button, as there is nothing to keep. */
@Composable
private fun ToKnow(
    heading: Int,
    onKnown: () -> Unit,
    words: @Composable () -> Unit,
) {
    BackHandler(onBack = onKnown)
    Page(
        heading = stringResource(heading),
        picture = null,
        actions = { MainButton(stringResource(R.string.ok), onKnown) },
    ) {
        words()
        Body(stringResource(R.string.share_from_another_app))
    }
}

/** Each press is about the newcomer that is named here, and about no other that comes meanwhile. */
@Composable
private fun AsksScreen(
    asks: ShareShows.Asks,
    shares: Shares,
) {
    BackHandler { shares.desk.closes(asks.next) }
    Page(
        heading = stringResource(R.string.share_replace_heading),
        picture = null,
        actions = {
            MainButton(
                stringResource(R.string.share_keep_first),
                onClick = { shares.drops(asks.next.number) },
            )
            SecondButton(
                stringResource(R.string.share_replace),
                onClick = { shares.replaces(asks.next.number) },
            )
        },
    ) {
        Body(stringResource(R.string.share_replace_next, asks.next.inWords()))
        Body(stringResource(R.string.share_replace_first, asks.first.inWords()))
        Body(stringResource(R.string.share_replace_not_you))
    }
}

@Composable
private fun WaitsScreen(
    share: Share,
    shares: Shares,
    why: String,
) {
    val desk = shares.desk
    BackHandler(onBack = desk::closes)
    Page(
        heading = stringResource(R.string.share_waits_heading),
        picture = null,
        actions = {
            SecondButton(
                stringResource(R.string.share_drop),
                onClick = {
                    shares.drops(share.number)
                    desk.closes()
                },
            )
            QuietButton(stringResource(R.string.back), desk::closes)
        },
    ) {
        Body(stringResource(R.string.share_waits_what, share.inWords()))
        Body(why)
        MissedLines(share.missed)
        Body(stringResource(R.string.share_kept))
        Body(stringResource(R.string.share_not_you))
    }
}

@Composable
private fun MissedLines(missed: Missed) {
    if (missed.hasLongText) Body(stringResource(R.string.share_missed_text))
    if (missed.tooMany > 0) Body(stringResource(R.string.share_missed_many, missed.tooMany))
    if (missed.tooLarge > 0) Body(stringResource(R.string.share_missed_large, missed.tooLarge))
    if (missed.unread > 0) {
        Body(stringResource(R.string.share_missed_unread, missed.unread))
        Body(stringResource(R.string.share_missed_unread_helps))
    }
    if (missed.hasOthers) Body(stringResource(R.string.share_missed_others))
}

/** Why a share still waits, by the host that is shown and by whether its page [knows] shares, and what helps. */
@Composable
internal fun Shown.whyNotPlaced(knows: Boolean?): String =
    stringResource(
        when {
            this is Shown.Nobody -> R.string.share_no_host
            knows == true -> R.string.share_on_page
            knows == false -> R.string.share_host_too_old
            else -> R.string.share_no_page
        },
    )

/** Of what kind it is, within a sentence. */
@Composable
private fun Share.inWords(): String {
    val pictures =
        if (images == 0) null else pluralStringResource(R.plurals.share_images, images, images)
    return when {
        pictures == null -> stringResource(R.string.share_text)
        hasText -> stringResource(R.string.share_text_and, pictures)
        else -> pictures
    }
}
