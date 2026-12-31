package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.NoticesDisk
import dev.kauneckas.swarmed.notices.NoticesOfHosts
import dev.kauneckas.swarmed.notices.PushAddress
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONException
import org.json.JSONObject

/**
 * What the files of the hosts have for their notices ([noticesIn]).
 *
 * **The address and what goes with it are encrypted,** by a key of their own in the Keystore, and bound to
 * the host and to the [Instance] they are of. What is encrypted once is not encrypted again for each
 * write of the rest.
 */
internal class KeptOfHosts(
    private val safe: KeySafe,
    private val entries: Entries,
    /** Does this once the files were read, and nothing else beside it. */
    private val alone: suspend (suspend () -> Boolean) -> Boolean,
) : NoticesOfHosts {
    private val there = MutableStateFlow(emptyMap<HostId, OfHost>())

    override val hosts: StateFlow<Map<HostId, NoticesDisk>> = there.asStateFlow()

    init {
        entries.tells(::are)
    }

    override suspend fun all(): Map<HostId, NoticesDisk> {
        alone { true }
        return there.value
    }

    override suspend fun unread(): UnreadHosts {
        lateinit var unread: UnreadHosts
        alone {
            unread = entries.unread()
            true
        }
        return unread
    }

    private fun are(all: Collection<Entry>) {
        val before = there.value
        val counting = all.filter { it.stands == EntryStands.Paired || !isNothingLeft(it.notices) }
        val now = counting.associate { it.id to (before[it.id] ?: OfHost(it.id)) }
        counting.forEach { now[it.id]?.reads(it) }
        (before - now.keys).values.forEach(OfHost::ends)
        there.value = now
    }

    private inner class OfHost(
        private val id: HostId,
    ) : NoticesDisk {
        /** The address as the file has it, and what it says. */
        private var sealed: Pair<ByteArray, PushAddress>? = null

        /** What [kept] was read from. */
        private var from: Pair<String?, EntryStands>? = null
        private val kept = MutableStateFlow(KeptNotices())

        override val now: StateFlow<KeptNotices> = kept.asStateFlow()

        fun reads(entry: Entry) {
            val next = entry.notices to entry.stands
            if (next == from) return
            from = next
            val all = noticesIn(entry.notices, ::opened)
            kept.value = if (entry.stands == EntryStands.Paired) all else all.forgotten()
        }

        fun ends() {
            kept.value = KeptNotices(isGone = true)
        }

        override suspend fun change(does: (KeptNotices) -> KeptNotices): Boolean =
            alone {
                val next = does(kept.value)
                // The same one says that there is nothing to write.
                next === kept.value ||
                    entries[id]?.let { written(it, next) }?.let(entries::save) == true
            }

        /** Null if the address cannot be encrypted now. */
        private fun written(
            entry: Entry,
            next: KeptNotices,
        ): Entry? {
            val instance = next.place?.instance
            val address = next.place?.address
            val bytes = if (instance == null || address == null) null else sealed(address, instance)
            val isWhole = address == null || bytes != null
            return if (isWhole) entry.with(next.writtenOver(entry.notices, bytes)) else null
        }

        private fun sealed(
            address: PushAddress,
            of: Instance,
        ): ByteArray? {
            val before = sealed?.takeIf { (_, it) -> it === address }
            val bytes = before?.first ?: safe.seal(address.written(), boundTo(of))
            if (bytes != null) sealed = bytes to address
            return bytes
        }

        private fun opened(
            bytes: ByteArray,
            of: Instance,
        ): PushAddress? {
            val before = sealed?.takeIf { (it, _) -> it.contentEquals(bytes) }?.second
            val address = before ?: safe.open(bytes, boundTo(of))?.let(::addressIn)
            if (address != null) sealed = bytes to address
            return address
        }

        private fun boundTo(of: Instance) = id.bytes() + "address of ${of.name}".toByteArray()
    }
}

private const val ADDRESS = "address"
private const val KEY = "key"
private const val SECRET = "secret"

private fun PushAddress.written(): ByteArray =
    JSONObject()
        .put(ADDRESS, address)
        .put(KEY, key)
        .put(SECRET, secret)
        .toString()
        .toByteArray()

private fun addressIn(opened: ByteArray): PushAddress? =
    try {
        with(JSONObject(String(opened))) {
            PushAddress(getString(ADDRESS), getString(KEY), getString(SECRET))
        }
    } catch (_: JSONException) {
        null
    }
