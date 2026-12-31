package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushStood

/**
 * What the phone keeps of one host for its notices. It never changes: each function gives another one.
 *
 * - **All of it is written at once,** and always before what follows from it is done ([next]). So the app
 *   may be killed at any moment, and whoever reads this at the next start goes on rightly.
 * - **What is heard late changes nothing.** Whoever waited for something says which [Instance] it is
 *   about ([at]). If the user has turned the notices off meanwhile, or the host is forgotten, it is not
 *   the one that is kept any more.
 * - **An instance that is over stays in [left]** until the push service was told, which needs no link.
 */
class KeptNotices(
    /** Whether the user wants notices of this host on this phone. */
    val isOn: Boolean = false,
    /** Null until a host that has notices on was reached. */
    val place: Place? = null,
    /** What the push service is still to forget. */
    val left: List<Instance> = emptyList(),
    /** Whether the host said last that notices are off there. */
    val isOffThere: Boolean = false,
    /** What the user was told last of what waits. */
    val told: LastTold = LastTold.Nothing,
    /** Whether the host is forgotten. Nothing but [left] counts then, and nobody turns it on. */
    val isGone: Boolean = false,
) {
    /** Whether a push for the instance of this [name] is the host's, and is to be shown. */
    fun isFor(name: String): Boolean = isOn && place?.instance?.name == name

    /** After the user turned the switch. What was told goes with the notices themselves. */
    fun turned(isOn: Boolean): KeptNotices =
        when {
            isGone || isOn == this.isOn -> this
            isOn -> KeptNotices(isOn = true, left = left)
            else -> KeptNotices(left = withoutPlace().left)
        }

    /** What stays of a host that the phone forgets. */
    fun forgotten(): KeptNotices = KeptNotices(left = withoutPlace().left, isGone = true)

    /**
     * What a host begins with that the phone was paired with anew. If it was not forgotten before, the
     * user still wants its notices as they did.
     */
    fun pairedAnew(): KeptNotices = KeptNotices(isOn, left = withoutPlace().left)

    /** With what a push for the instance of this [name] told the user. */
    fun told(
        name: String,
        now: LastTold,
    ): KeptNotices = if (isFor(name)) with(told = now) else this

    /** With what became of the place, if it is still the one with the instance of this [name]. */
    fun at(
        name: String,
        change: Place.() -> Place,
    ): KeptNotices = if (isFor(name)) with(place = place?.change()) else this

    /** Once the push service has forgotten this one. */
    fun without(gone: Instance): KeptNotices = with(left = left.filter { it.name != gone.name })

    /** With what the host [said] just now, to an app of this [version]. */
    fun heard(
        said: PushStood.Stands,
        version: String,
    ): KeptNotices {
        val key = said.key
        val isOffThere = !said.on || key == null
        val isOver = key != null && place?.isOver(key, said.registered, version) == true
        return when {
            !isOn -> this
            isOffThere -> with(isOffThere = true)
            isOver -> withoutPlace().with(isOffThere = false)
            else -> with(isOffThere = false)
        }
    }

    override fun toString(): String = "KeptNotices(isOn=$isOn, place=$place)"

    /** The place is over with this write, and the push service hears of it after that. */
    private fun withoutPlace(): KeptNotices =
        KeptNotices(isOn, null, left + listOfNotNull(place?.instance), isOffThere, told, isGone)

    /** The same one where all of it is as it was, so that nothing is written on each link. */
    fun with(
        place: Place? = this.place,
        left: List<Instance> = this.left,
        isOffThere: Boolean = this.isOffThere,
        told: LastTold = this.told,
    ): KeptNotices {
        val isPlaceSame = place === this.place && isOffThere == this.isOffThere
        val isSame = isPlaceSame && left == this.left && told == this.told
        return if (isSame) this else KeptNotices(isOn, place, left, isOffThere, told, isGone)
    }
}
