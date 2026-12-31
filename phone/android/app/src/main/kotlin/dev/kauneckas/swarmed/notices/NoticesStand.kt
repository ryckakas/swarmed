package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.WaitingKind

/** How the notices of one host stand on this phone, for the screen to say. */
internal sealed interface NoticesStand {
    /** The user has not turned them on. */
    data object Off : NoticesStand

    data object BeingSetUp : NoticesStand

    /** They come, but for the kinds that the user turned [off] in Android's settings. */
    data class On(
        val off: Set<WaitingKind>,
    ) : NoticesStand

    /** Android lets the app show none. */
    data object NoPermission : NoticesStand

    /** The phone has no Google Play services. */
    data object NoPlayServices : NoticesStand

    /** The host is from before there were any. */
    data object HostTooOld : NoticesStand

    /** They are off on the host, where only its user can turn them on. */
    data object OffOnHost : NoticesStand

    /** They are set up over the next link to the host. There may be one, over which it did not come to that. */
    data object NotConnected : NoticesStand

    /** Google's service did not answer. It is asked again over the next link. */
    data object GoogleNotReached : NoticesStand

    /** The host could not do it, and its user has to look there. */
    data object HostAtFault : NoticesStand

    /** The host does not take what this app says, or this app cannot read what the host says. */
    data object AppNotUnderstood : NoticesStand
}

/** What Android lets the app show, which is the same for all hosts. */
internal data class AndroidLets(
    /** Whether it may show any notice at all. */
    val showAny: Boolean,
    /** The kinds that the user turned off. */
    val off: Set<WaitingKind>,
)

/** What the app is doing for the notices of a host just now, which is in no file. */
internal data class Doing(
    /** Whether something is under way that needs the host. */
    val isBusy: Boolean = false,
    /** What kept them from being set up, or null if nothing is known to. */
    val found: NoticesStand? = null,
)

/**
 * What there is to say, and never "on" where something is known to be in the way.
 *
 * - **That Android lets the app show nothing is known at once,** without the host and without Google. So
 *   it comes first, and nothing else takes its place a moment later.
 * - **They stay on while the host is asked,** and while it is told of another kind that is off: Android
 *   itself shows none of that kind.
 */
internal fun KeptNotices.stand(
    doing: Doing,
    lets: AndroidLets,
): NoticesStand =
    when {
        !isOn -> NoticesStand.Off
        !lets.showAny -> NoticesStand.NoPermission
        doing.found != null -> doing.found
        isOffThere -> NoticesStand.OffOnHost
        place?.isRefused(lets.off) == true -> NoticesStand.AppNotUnderstood
        place?.hostHas == HostHas.Yes && !place.isSpent -> NoticesStand.On(lets.off)
        doing.isBusy -> NoticesStand.BeingSetUp
        else -> NoticesStand.NotConnected
    }
