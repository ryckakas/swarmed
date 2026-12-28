package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import java.io.File

/**
 * The UI of each host, which the app's page is loaded from, in [folder], which has to be where no
 * backup looks. The page's files are nothing of the user's: only what every Swarmed of that version
 * has. What is the user's lies beside them, and goes with them: the look that the page is drawn in
 * ([KeptLook]).
 *
 * There may be only one of these in a process, since nobody else may change the folder meanwhile.
 *
 * **A host's folder is named by a hash of its ID** ([nameOf]), since a path stands in the texts of
 * exceptions and in Android's own logs.
 *
 * **Only paired hosts have one.** That of a forgotten host is deleted at once, and at each start all
 * are that no paired host has: so an app that was killed halfway through finishes it.
 */
class PageFiles(
    private val folder: File,
    /** Where the disk is read and written. */
    private val disk: CoroutineDispatcher,
) {
    private val uis = mutableMapOf<String, HostUi>()

    /** The UI of [host], always the same one. */
    fun of(host: HostId): HostUi =
        synchronized(uis) {
            val name = nameOf(host)
            uis.getOrPut(name) { HostUi(File(folder, name), disk) }
        }

    /** Deletes the UI of [host], which the app has forgotten. A page of it gets nothing any more. */
    suspend fun forget(host: HostId) = withContext(disk) { delete(nameOf(host)) }

    /**
     * Deletes the UI of every host but [hosts], which are all that the phone is paired with. Nothing
     * may follow one of the others any more.
     */
    suspend fun keepOnly(hosts: Collection<HostId>) =
        withContext(disk) {
            val names = hosts.map(::nameOf).toSet()
            val there = synchronized(uis) { uis.keys.toSet() } + folder.list().orEmpty()
            (there - names).forEach(::delete)
        }

    /** The one place that deletes a host's folder, with all that is in it. */
    private fun delete(name: String) {
        synchronized(uis) { uis.remove(name) }?.letGo()
        deleteAll(File(folder, name))
    }

    companion object {
        /** The name of whatever the app keeps for [host] alone: its folder here, and its file. */
        fun nameOf(host: HostId): String = host.hashed()
    }
}
