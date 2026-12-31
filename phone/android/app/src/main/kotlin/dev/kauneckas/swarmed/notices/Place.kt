package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.WaitingKind

/**
 * Where one host sends its notices, and how much of that it knows.
 *
 * **An address that the host may have had, and has no more, is dead.** The host would take it again,
 * since it cannot tell, and no notice would ever come. So [hostHas] is on the disk before the host is
 * told, and only what is certain takes it back.
 */
class Place(
    val instance: Instance,
    /** None until the push service has given one out. */
    val address: PushAddress? = null,
    val hostHas: HostHas = HostHas.No,
    /** The kinds that are off as the host has them, or null where that is not certain. */
    val toldOff: Set<WaitingKind>? = null,
    val refused: Refused? = null,
    /** Whether a push to it could not be opened, or the push service has no address for it any more. */
    val isSpent: Boolean = false,
) {
    /** Whether the host knows all that there is to tell it. */
    fun isTold(off: Set<WaitingKind>): Boolean = hostHas == HostHas.Yes && toldOff == off

    fun isRefused(off: Set<WaitingKind>): Boolean = refused?.off == off

    /**
     * Whether nothing can come of it any more: by itself, or since the host signs with [key] and says
     * whether it [has an address][isRegistered] of this phone's.
     *
     * What the host did not take from an app of another version is over too. That one may have got the
     * address wrongly or have told it wrongly, so all of it is done anew.
     */
    fun isOver(
        key: String,
        isRegistered: Boolean,
        version: String,
    ): Boolean {
        val isDead = hostHas != HostHas.No && !isRegistered
        val isOfAnother = refused != null && refused.version != version
        return isSpent || isDead || isOfAnother || instance.signer != key
    }

    /** With the one that the push service was asked for, unless that said another since. */
    fun with(address: PushAddress): Place =
        if (this.address == null) Place(instance, address, isSpent = isSpent) else this

    /** As it is before the host is told: from then on the host may have it. */
    fun beingTold(): Place =
        with(hostHas = if (hostHas == HostHas.No) HostHas.Perhaps else hostHas, toldOff = null)

    fun taken(off: Set<WaitingKind>): Place = with(HostHas.Yes, off)

    /** What the host knew [before] is what it knows, as it did not take what it was told. */
    fun asBefore(
        before: Place,
        refused: Refused? = null,
    ): Place = with(before.hostHas, before.toldOff, refused ?: before.refused)

    /** Nothing can come of it any more. It goes once the host says again how notices stand. */
    fun spent(): Place = with(isSpent = true)

    /**
     * With what the push service says by itself: the address [now], or null if there is none. Another one is
     * for the same instance, so nobody asks for one again, and the host is only told where that is now. It
     * never had this one, so it is not dead, whatever became of the one before.
     */
    fun hearsOf(now: PushAddress?): Place =
        when {
            // What could not be opened says something of the keys, and those are the same.
            isSpent -> this

            now == null -> if (address == null) this else spent()

            address?.isSameAs(now) == true -> this

            else -> Place(instance, now)
        }

    override fun toString(): String = "Place($hostHas)"

    private fun with(
        hostHas: HostHas = this.hostHas,
        toldOff: Set<WaitingKind>? = this.toldOff,
        refused: Refused? = this.refused,
        isSpent: Boolean = this.isSpent,
    ): Place = Place(instance, address, hostHas, toldOff, refused, isSpent)
}

/**
 * What [became] of this place where its address is still the one of [before], which that is about. The push
 * service may have said another meanwhile, and of that nothing is known yet.
 */
internal fun Place.ifAsIn(
    before: Place,
    became: Place.() -> Place,
): Place = if (before.address?.let { address?.isSameAs(it) } == true) became() else this

/** Whether a host has an address, as far as the phone knows. */
enum class HostHas {
    /** It cannot have it: it was not told, or did not take it. */
    No,

    /** It was told, and nobody heard what came of that. */
    Perhaps,

    /** It said so. */
    Yes,
}

/**
 * That the host does not take an address with these kinds [off]. It would say the same each time, so it
 * is not told again by this version of the app.
 */
class Refused(
    val off: Set<WaitingKind>,
    /** The version of the app that told it. */
    val version: String,
)
