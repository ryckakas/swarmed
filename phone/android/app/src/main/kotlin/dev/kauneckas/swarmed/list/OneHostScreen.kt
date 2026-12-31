package dev.kauneckas.swarmed.list

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.HostPicture
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.Told
import dev.kauneckas.swarmed.decoration
import dev.kauneckas.swarmed.pairing.Choices
import dev.kauneckas.swarmed.pairing.Host
import dev.kauneckas.swarmed.paragraphs
import dev.kauneckas.swarmed.shownHostName

/**
 * What the user can change about one host. What there is to say of the link to it is the end of the
 * words, since that changes by itself and would move whatever is below it.
 *
 * [tries] is a button that helps with the link, where one does, and [link] are the words. [notices] is
 * the row of the host's notices, which keeps its room.
 */
@Composable
internal fun OneHostScreen(
    one: OneHost,
    list: HostList,
    notices: @Composable ColumnScope.() -> Unit,
    tries: @Composable ColumnScope.() -> Unit,
    link: @Composable ColumnScope.() -> Unit,
) {
    val all by list.all.collectAsState()
    Page(
        heading = shownHostName(one.host.name),
        picture = decoration { HostPicture(one.colour) },
        actions = {
            tries()
            MainButton(stringResource(R.string.done), { list.save() })
            SecondButton(stringResource(R.string.unpair), list::unpair)
        },
    ) {
        Choices(one, all)
        notices()
        link()
    }
}

/**
 * Asks once whether the user means it, and says what is lost.
 *
 * The button that does it stands above the one that does nothing, which comes up where the user has
 * just pressed to get here.
 */
@Composable
internal fun UnpairScreen(
    one: OneHost,
    list: HostList,
) {
    val host = one.host
    val busy = stringResource(R.string.unpairing).takeIf { one.unpairing == Unpairing.GoesOn }
    Page(
        heading = stringResource(R.string.unpair_heading),
        picture = decoration { Host(host.name, host.colour) },
        actions = {
            MainButton(stringResource(R.string.unpair), list::unpairNow, busy)
            SecondButton(stringResource(R.string.cancel), list::back)
        },
    ) {
        val lost =
            if (host.name.isEmpty()) {
                stringResource(R.string.unpair_body_unnamed)
            } else {
                stringResource(R.string.unpair_body, shownHostName(host.name))
            }
        // One place for both, so that TalkBack says what comes there in turn.
        Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
            if (one.unpairing == Unpairing.NoRoom) {
                Told(
                    stringResource(R.string.unpair_no_room),
                    paragraphs(R.string.unpair_no_room_body),
                )
            } else {
                Body(lost)
            }
        }
    }
}
