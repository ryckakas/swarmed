package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KeySafe
import dev.kauneckas.swarmed.hosts.KnownHost
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import java.io.File

/**
 * The UI of each host, which the app's page is loaded from, in [folder], which has to be where no
 * backup looks. The page's files are nothing of the user's: only what every Swarmed of that version
 * has. What is the user's lies beside them, and goes with them: the look that the page is drawn in
 * ([KeptLook]), and what they typed there and have not sent ([DraftsFile]).
 *
 * There may be only one of these in a process, since nobody else may change the folder meanwhile.
 *
 * **A host's folder is named by a hash of its ID** ([nameOf]), since a path stands in the texts of
 * exceptions and in Android's own logs.
 *
 * **It goes with the host, and with nothing else.** That of a forgotten host is deleted at once, and
 * at each start whatever has a name that is not in use ([Hosts.namesInUse]): so an app that was killed
 * halfway through finishes it. A host whose file cannot be read just then keeps its folder.
 */
class PageFiles(
    private val folder: File,
    /** Where the disk is read and written. */
    private val disk: CoroutineDispatcher,
    /** Encrypts what the user typed. */
    private val safe: KeySafe,
    /** The time, in milliseconds since 1970. */
    private val clock: () -> Long,
) {
    private val uis = mutableMapOf<String, HostUi>()

    /** The UI of [host], always the same one until that is forgotten. */
    fun of(host: KnownHost): HostUi =
        synchronized(uis) {
            val its = File(folder, nameOf(host.id))
            uis.getOrPut(its.name) {
                HostUi(its, disk, DraftsFile(its, host.id, host.profile, safe), clock)
            }
        }

    /** Deletes the UI of [host], which the app has forgotten. A page of it gets nothing any more. */
    suspend fun forget(host: HostId) = withContext(disk) { delete(nameOf(host)) }

    /**
     * Deletes the UI of every host but those with these [names], as [nameOf] gives them. Nothing may
     * follow one of the others any more.
     */
    suspend fun keepOnly(names: Set<String>) =
        withContext(disk) {
            val there = synchronized(uis) { uis.keys.toSet() } + folder.list().orEmpty()
            (there - names).forEach(::delete)
        }

    /** Deletes what the user typed so long ago that they have no use for it, whichever host it is for. */
    suspend fun oldDraftsGo() =
        withContext(disk) {
            folder.listFiles().orEmpty().forEach { DraftsFile.oldGoes(it, clock()) }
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
