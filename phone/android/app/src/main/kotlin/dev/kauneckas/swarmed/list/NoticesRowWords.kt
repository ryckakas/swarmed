package dev.kauneckas.swarmed.list

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.amongWords
import dev.kauneckas.swarmed.notices.NoticesStand
import dev.kauneckas.swarmed.notices.SampleCame
import dev.kauneckas.swarmed.rust.WaitingKind

/** What came of a press in the row of the notices. */
internal enum class NoticesCame(
    val words: Int,
) {
    /** The switch was turned, and the phone could not keep that. */
    NotKept(R.string.lock_row_not_kept),

    Taken(R.string.notices_tried_taken),
    SetUpAnew(R.string.notices_tried_set_up_anew),
    GoogleNotReached(R.string.notices_tried_google_not_reached),
    TooSoon(R.string.notices_tried_too_soon),
    HostAtFault(R.string.notices_row_host_at_fault),
    NotAsked(R.string.notices_tried_not_asked),
    NobodyKnows(R.string.notices_tried_nobody_knows),
}

/** Null where how things stand by now says it all. */
internal fun SampleCame.inTheRow(): NoticesCame? =
    when (this) {
        SampleCame.Taken -> NoticesCame.Taken
        SampleCame.SetUpAnew -> NoticesCame.SetUpAnew
        SampleCame.SeeSwitch -> null
        SampleCame.GoogleNotReached -> NoticesCame.GoogleNotReached
        SampleCame.TooSoon -> NoticesCame.TooSoon
        SampleCame.HostAtFault -> NoticesCame.HostAtFault
        SampleCame.NotAsked -> NoticesCame.NotAsked
        SampleCame.NobodyKnows -> NoticesCame.NobodyKnows
    }

/** What a host is called where a sentence begins, and [within] one. */
internal class HostInWords(
    val first: String,
    val within: String,
)

@Composable
internal fun hostInWords(name: String): HostInWords =
    if (name.isEmpty()) {
        HostInWords(
            stringResource(R.string.notices_row_this_host_first),
            stringResource(R.string.notices_row_this_host),
        )
    } else {
        HostInWords(amongWords(name), amongWords(name))
    }

@Composable
internal fun NoticesCame.said(host: HostInWords): String = stringResource(words, host.first)

@Composable
internal fun NoticesStand.said(host: HostInWords): String =
    when (this) {
        is NoticesStand.Off -> {
            stringResource(R.string.notices_row_off, host.within)
        }

        is NoticesStand.BeingSetUp -> {
            stringResource(R.string.notices_row_being_set_up)
        }

        is NoticesStand.On -> {
            on(off, host)
        }

        is NoticesStand.NoPermission -> {
            stringResource(R.string.notices_row_no_permission)
        }

        is NoticesStand.NoPlayServices -> {
            stringResource(R.string.notices_row_no_play_services)
        }

        is NoticesStand.HostTooOld -> {
            stringResource(R.string.notices_row_host_too_old, host.first)
        }

        is NoticesStand.OffOnHost -> {
            stringResource(R.string.notices_row_off_there, host.within)
        }

        is NoticesStand.NotConnected -> {
            stringResource(
                R.string.notices_row_not_connected,
                host.within,
            )
        }

        is NoticesStand.GoogleNotReached -> {
            stringResource(R.string.notices_row_no_google)
        }

        is NoticesStand.HostAtFault -> {
            stringResource(
                R.string.notices_row_host_at_fault,
                host.first,
            )
        }

        is NoticesStand.AppNotUnderstood -> {
            stringResource(
                R.string.notices_row_not_taken,
                host.first,
            )
        }
    }

@Composable
private fun on(
    off: Set<WaitingKind>,
    host: HostInWords,
): String {
    val on = stringResource(R.string.notices_row_on, host.within)
    val kinds = WaitingKind.entries.filter { it in off }.map { stringResource(it.sessions()) }
    if (kinds.isEmpty()) return on
    return "$on ${stringResource(R.string.notices_row_kinds_off, kinds.joinToString(", "))}"
}

private fun WaitingKind.sessions(): Int =
    when (this) {
        WaitingKind.NeedsYou -> R.string.notices_row_need_you
        WaitingKind.Failed -> R.string.notices_row_failed
        WaitingKind.Finished -> R.string.notices_row_finished
    }

/** With two kinds off, since with all three Android lets the app show nothing. */
@Composable
internal fun allThatTheRowSays(host: HostInWords): List<String> {
    val on = WaitingKind.entries.map { NoticesStand.On(WaitingKind.entries.toSet() - it) }
    return (on + others).map { it.said(host) } + NoticesCame.entries.map { it.said(host) }
}

private val others =
    listOf(
        NoticesStand.Off,
        NoticesStand.BeingSetUp,
        NoticesStand.NoPermission,
        NoticesStand.NoPlayServices,
        NoticesStand.HostTooOld,
        NoticesStand.OffOnHost,
        NoticesStand.NotConnected,
        NoticesStand.GoogleNotReached,
        NoticesStand.HostAtFault,
        NoticesStand.AppNotUnderstood,
    )
