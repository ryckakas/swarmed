package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.rust.Pushed

/**
 * What the push service says, whether the app has a screen, is locked or was only started for it.
 *
 * - **It asks neither the lock nor a host,** and needs nothing but the files. What there is to mend it
 *   only notes: that is done over the next link.
 * - **An instance that no host has any more is given up,** as that of a host which was forgotten while a
 *   push was under way. Nothing is shown of what comes for it.
 */
internal class HearsPushes(
    private val kept: NoticesOfHosts,
    private val addresses: LibraryAddresses,
    private val reads: (ByteArray) -> Pushed,
    private val shows: ShowsNotices,
) {
    /** A push came for this [instance], and says this once [decrypted]. */
    suspend fun message(
        instance: String,
        decrypted: ByteArray,
    ) = hostOf(instance) { id, disk -> shows.says(id, disk, instance, reads(decrypted)) }

    /** One came that the phone has no key for, or that is broken. Nobody knows what it says. */
    suspend fun unread(instance: String) = hostOf(instance) { _, disk -> disk.notesSpent(instance) }

    /** This is the [address] of the instance from now on, or it has none any more. */
    suspend fun address(
        instance: String,
        address: PushAddress?,
    ) {
        val got = address?.let(AddressGot::Got) ?: AddressGot.NotReached
        val isAwaited = addresses.answered(instance, got)
        if (!isAwaited) hostOf(instance) { _, disk -> disk.notesAddress(instance, address) }
    }

    /** There is no address for it, for the reason that [got] has. */
    fun failed(
        instance: String,
        got: AddressGot,
    ) {
        addresses.answered(instance, got)
    }

    private suspend fun hostOf(
        instance: String,
        does: suspend (HostId, NoticesDisk) -> Unit,
    ) {
        val found = kept.all().entries.find { (_, disk) -> disk.now.value.isFor(instance) }
        if (found == null) addresses.forgets(instance) else does(found.key, found.value)
    }
}
