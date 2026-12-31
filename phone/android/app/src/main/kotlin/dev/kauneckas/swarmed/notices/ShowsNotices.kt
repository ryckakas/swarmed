package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.rust.Pushed
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Has the notices on the screen be as a host, its page and the user want them.
 *
 * - **One thing at a time,** for all hosts. So nothing is posted for a host whose notices the user turned
 *   off, or that they removed, just before: whoever posts looks first, and whoever turned them off takes
 *   away after that what is there.
 * - **First the screen, then the disk.** If the app is killed between the two, or the disk does not take
 *   it, the next push posts the same once more, which is better than never. So a host can be gone by the
 *   time of the write, and then what was just posted goes again.
 */
internal class ShowsNotices(
    private val hosts: Hosts,
    private val tray: Tray,
    /** Which sessions of a host still wait by its page, or null while that does not count. */
    private val onPage: (HostId) -> Set<Long>?,
    /** Which start of the phone this is. */
    private val start: () -> Long,
    private val beside: CoroutineDispatcher,
) {
    private val one = Mutex()

    /** A push for this [instance] of the host [id] has [said] this. */
    suspend fun says(
        id: HostId,
        disk: NoticesDisk,
        instance: String,
        said: Pushed,
    ) = alone {
        val kept = disk.now.value
        val host = hosted(id)
        if (host != null && kept.isFor(instance)) {
            when (said) {
                is Pushed.Waits -> disk.shows(host, instance, kept.told, said)
                is Pushed.Sample -> tray.sample(host)
                is Pushed.NotPaired -> hosts.notPaired(id, instance)
                is Pushed.SomethingWaits -> if (onPage(id) == null) tray.something(host)
                is Pushed.Unknown -> Unit
            }
            // Forgotten or turned off, by this push or meanwhile: whoever did that may find nothing to take
            // away yet.
            if (!disk.now.value.isOn) tray.allGo(host, said.sessions())
        }
    }

    private suspend fun NoticesDisk.shows(
        host: NoticeHost,
        instance: String,
        before: LastTold,
        list: Pushed.Waits,
    ) {
        val waits = onPage(host.id)
        val show = before.after(list, start(), waits, tray.sessions(host))
        if (show.told === before) return
        tray.shows(host, show) { _, onScreen -> waits.atMost(list.more, onScreen) }
        tray.somethingGoes(host.hash)
        change { it.told(instance, show.told) }
    }

    /** The page of the host [id] says that these [sessions] still wait. */
    suspend fun heldTo(
        id: HostId,
        disk: NoticesDisk,
        sessions: Set<Long>,
    ) = alone {
        val kept = disk.now.value
        val host = hosted(id)
        if (host != null && kept.isOn) {
            val show = kept.told.heldTo(sessions, tray.sessions(host))
            tray.shows(host, show) { before, onScreen -> sessions.atMost(before, onScreen) }
            tray.somethingGoes(host.hash)
        }
    }

    /** The user has the host [id] before them, and sees what waits there. */
    suspend fun isSeen(id: HostId) = alone { tray.somethingGoes(id.hashed()) }

    /**
     * Android lets the app show something else than before. It took away the notices of what was turned off,
     * and showed none of what came for it since. So whatever has no notice now is posted by the next push.
     */
    suspend fun letsChanged() =
        alone {
            hosts.notices.all().forEach { (id, disk) ->
                val there = hosted(id)?.let(tray::sessions).orEmpty()
                disk.change { it.with(told = it.told.onlyOf(there)) }
            }
        }

    /**
     * Takes away what no push ever would: all of the hosts whose notices are not on, or that are gone, and
     * the sessions of which nothing is kept, as of before a host was paired anew. Those of a host whose file
     * could not be read stay. Once it can be, they are told by it, and no push would post them again.
     */
    suspend fun othersGo() =
        alone {
            val on =
                hosts.notices
                    .all()
                    .mapValues { (_, disk) ->
                        disk.now.value
                    }.filterValues { it.isOn }
            tray.keepsOnly(
                on.entries.associate { (id, kept) ->
                    id.hashed() to
                        kept.told.waits
                            .map { it.session }
                            .toSet()
                },
                hosts.notices.unread()::mayHave,
            )
        }

    /** Of so [many] more that wait, only what the page has too and what has no notice. */
    private fun Set<Long>?.atMost(
        many: Long,
        onScreen: Set<Long>,
    ): Long = if (this == null) many else minOf(many, (this - onScreen).size.toLong())

    private fun Pushed.sessions(): List<Long> =
        (this as? Pushed.Waits)?.waits.orEmpty().map { it.wait.session }

    private fun hosted(id: HostId): NoticeHost? =
        hosts.all.value
            .find { it.id == id }
            ?.let { NoticeHost(id, it.name) }

    private suspend fun alone(does: suspend () -> Unit) =
        withContext(beside) { one.withLock { does() } }
}
