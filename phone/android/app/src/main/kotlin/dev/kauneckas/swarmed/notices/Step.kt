package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.WaitingKind

/** What is to be done next for the notices of a host, by [next]. */
internal sealed interface Step {
    /** What has to be on the disk before it is done. */
    val first: KeptNotices

    /** The push service is to forget [instance]. */
    class GivesUp(
        override val first: KeptNotices,
        val instance: Instance,
    ) : Step

    /** The push service is to give an address for [instance]. */
    class GetsAddress(
        override val first: KeptNotices,
        val instance: Instance,
    ) : Step

    /** The host is to be told where its notices go, of which it knew what is in [before]. */
    class Tells(
        override val first: KeptNotices,
        val before: Place,
        val registration: PushRegistration,
    ) : Step

    /** The host is to send nothing any more. */
    class Ends(
        override val first: KeptNotices,
    ) : Step

    /** There is nothing to do until something changes. */
    class Rests(
        override val first: KeptNotices,
    ) : Step
}

/**
 * What is to be done next, and what has to be written before. It is the whole rule, together with what
 * [KeptNotices.heard] makes of the host's word.
 *
 * - **What is over goes first,** also without a link.
 * - **A new instance is on the disk before the push service hears of it,** or one that the app was killed
 *   over would stay there for good. One that has no address yet is asked for again.
 * - **That the host may have an address is on the disk before it is told** ([Place]).
 * - **Off here, and the host still has an address:** the user turned the notices off while there was no
 *   link, or the host's answer to that was lost.
 */
internal fun KeptNotices.next(
    /** What the host said over this link, or null without one. */
    host: PushStood.Stands?,
    /** The kinds that the user turned off on this phone. */
    off: Set<WaitingKind>,
    /** Makes up the name of an instance. */
    fresh: () -> String,
): Step {
    val over = left.firstOrNull()
    val key = host?.takeIf { it.on }?.key
    return when {
        over != null -> Step.GivesUp(this, over)
        host == null || isGone -> Step.Rests(this)
        !isOn -> if (host.registered) Step.Ends(this) else Step.Rests(this)
        key == null -> Step.Rests(this)
        else -> setsUp(place ?: Place(Instance(fresh(), key)), off)
    }
}

private fun KeptNotices.setsUp(
    place: Place,
    off: Set<WaitingKind>,
): Step {
    val registration = place.registration(off)
    // One that is spent since the host was asked goes as that is asked again.
    val hasNoneToTell = place.isSpent || place.isTold(off) || place.isRefused(off)
    return when {
        registration == null -> Step.GetsAddress(with(place = place), place.instance)
        hasNoneToTell -> Step.Rests(this)
        else -> Step.Tells(with(place = place.beingTold()), place, registration)
    }
}

/** What the host is told, or null while there is no address. */
internal fun Place.registration(off: Set<WaitingKind>): PushRegistration? =
    address?.let { PushRegistration(it.address, instance.signer, it.key, it.secret, off) }
