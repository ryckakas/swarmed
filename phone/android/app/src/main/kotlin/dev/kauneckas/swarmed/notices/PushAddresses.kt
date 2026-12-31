package dev.kauneckas.swarmed.notices

/**
 * The phone's push service, as far as the rules of the notices go: it gives out an address for each
 * [Instance], and ends it again. Google's stands behind it, over UnifiedPush.
 *
 * - **A failure is a value here,** and each call comes to an end by itself, also where nobody answers.
 * - **Whoever waits may go.** What the push service says after that is for nobody, and nothing breaks if
 *   the same is asked again.
 */
internal interface PushAddresses {
    /**
     * An address for [instance] that takes pushes signed with its key alone. Asked again for the same
     * instance it gives the one that this has.
     */
    suspend fun address(instance: Instance): AddressGot

    /** Has the push service forget [instance] and its address. It is no error if it knows none. */
    suspend fun giveUp(instance: Instance)
}

/** What came of asking for an address. */
internal sealed interface AddressGot {
    class Got(
        val address: PushAddress,
    ) : AddressGot {
        override fun toString(): String = "Got"
    }

    /** This phone has no Google Play services, without which there is no address. */
    data object NoPlayServices : AddressGot

    /** The push service was not reached, or did not answer. It may the next time. */
    data object NotReached : AddressGot
}

/** One registration with the push service. */
internal class Instance(
    /**
     * Made up at random for this one alone. The push library writes it into Android's log, so it says
     * nothing of the host.
     */
    val name: String,
    /** The host's key, by [dev.kauneckas.swarmed.rust.PushStood.Stands.key]. */
    val signer: String,
) {
    override fun toString(): String = "Instance"
}

/** Where a phone gets its pushes, and what they are encrypted with. All three are secrets. */
internal class PushAddress(
    val address: String,
    val key: String,
    val secret: String,
) {
    fun isSameAs(other: PushAddress): Boolean =
        address == other.address && key == other.key && secret == other.secret

    override fun toString(): String = "PushAddress"
}
