package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.rust.Pushed
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async

/**
 * What the push service says, whether the app has a screen, is locked or was only started for it.
 *
 * - **It asks neither the lock nor a host,** and needs nothing but the files. What there is to mend it
 *   only notes: that is done over the next link.
 * - **An instance that no host has any more is given up,** as that of a host which was forgotten while a
 *   push was under way. Nothing is shown of what comes for it. While a host's file could not be read it
 *   may be that one's, and is left alone: given up, the host would send to an address that is no more.
 */
internal class HearsPushes(
    private val kept: NoticesOfHosts,
    private val addresses: LibraryAddresses,
    private val reads: (ByteArray) -> Pushed,
    private val shows: ShowsNotices,
    /** Has the files of forgotten hosts be gone, and waits for that. */
    private val forgottenGo: suspend () -> Unit,
    private val beside: CoroutineDispatcher,
) {
    /**
     * Has [what] done, and waits for that. Whoever waits may go at any moment. Then nothing more is begun,
     * and a write to the disk that is under way is still done whole, with nobody waiting for it.
     */
    suspend fun does(what: suspend HearsPushes.() -> Unit) {
        val work = CoroutineScope(beside).async { what() }
        try {
            work.await()
        } finally {
            work.cancel()
        }
    }

    /** A push came for this [instance], and says this once [decrypted]. */
    suspend fun message(
        instance: String,
        decrypted: ByteArray,
    ) = hostOf(instance) { id, disk ->
        val said = reads(decrypted)
        shows.says(id, disk, instance, said)
        // Before the broadcast is over, after which Android may end the app: what the user typed for a
        // host is not to be there until the next start.
        if (said is Pushed.NotPaired) forgottenGo()
    }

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
        if (found != null) {
            does(found.key, found.value)
        } else if (kept.unread().isNone) {
            addresses.forgets(instance)
        }
    }
}
