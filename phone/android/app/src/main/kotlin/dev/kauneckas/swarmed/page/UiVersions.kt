package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File

/**
 * The versions of one host's UI that the phone has, each in a folder of [folder] that its fingerprint
 * names. [Shelf] says which one a new page gets, and which ones go. Whatever else lies there is none of
 * them, such as the [KeptLook].
 */
internal class UiVersions(
    private val folder: File,
    /** Where folders are deleted when a page is gone. */
    private val scope: CoroutineScope,
    /** Called when a page finds that a file is not here that has to be. */
    private val lacking: () -> Unit,
) {
    /** Locked for a moment by whoever looks at it or changes it, on any thread. */
    private val shelf = Shelf()
    private val canOpen = MutableStateFlow(false)

    /** Held while folders are deleted, so that none is that was just named. */
    private val tidying = Mutex()

    /** Whether [open] gives a page. */
    val opens: StateFlow<Boolean> = canOpen.asStateFlow()

    /** Finds what an earlier start of the app left. */
    suspend fun load() {
        val found =
            folder.listFiles().orEmpty().mapNotNull { file ->
                Fingerprint.read(file.name)?.let { UiVersion(it, VersionFolder(file)) }
            }
        found.forEach(UiVersion::load)
        change {
            found.associateByTo(all) { it.fingerprint }
            findNewest()
        }
        tidy()
    }

    fun open(): OpenPage? =
        change {
            forNewPage()?.let { OpenPage(it, ::lacks, ::gone).also(pages::add) }
        }

    /** The host has the version [fingerprint] from now on, until it has another or is [unnamed]. */
    suspend fun name(fingerprint: Fingerprint): UiVersion {
        val version =
            tidying.withLock {
                change {
                    val folder = VersionFolder(File(folder, fingerprint.hex))
                    val version = all.getOrPut(fingerprint) { UiVersion(fingerprint, folder) }
                    all.values.forEach { it.over = it !== version }
                    named = version
                    version
                }
            }
        // The host went back to one that is still here.
        if (version.number != null && version !== shelf.newest) becomesNewest(version)
        tidy()
        return version
    }

    /** Nobody knows any more what the host has, or it [hasNone]. */
    fun unnamed(hasNone: Boolean = false) =
        change {
            named = null
            if (hasNone) all.values.forEach { it.over = true }
        }

    /** No more files of [version] come for now, or they do again. */
    fun stop(
        version: UiVersion,
        stopped: Boolean,
    ) = change { version.over = stopped }

    /** Looks again whether there is a version for a new page. */
    fun settled() = change {}

    /** Notes that all of [version] is here. False if the phone could not write that. */
    suspend fun becomesNewest(version: UiVersion): Boolean {
        val number = (shelf.newest?.number ?: 0) + 1
        val written = version.list?.let { version.folder.markWhole(it, number) } == true
        // One that was whole before stays so: only the next start may take another for the newest.
        val stays = written || version.number != null
        if (stays) {
            change {
                version.number = number
                newest = version
            }
            tidy()
        }
        return stays
    }

    private suspend fun tidy() =
        tidying.withLock {
            val useless = synchronized(shelf) { shelf.takeUseless() }
            useless.forEach { it.folder.delete() }
        }

    /** A file of [version] is gone or cannot be read, so it is not whole any more. */
    private fun lacks(version: UiVersion) {
        change {
            version.number = null
            findNewest()
        }
        lacking()
    }

    private fun gone(page: OpenPage) {
        change { pages -= page }
        scope.launch { tidy() }
    }

    /** Does it, and then has everybody know how things stand who wants to. */
    private fun <T> change(does: Shelf.() -> T): T =
        synchronized(shelf) {
            shelf.does().also {
                canOpen.value = shelf.forNewPage() != null
                // A copy, since who hears of it may open or close a page at once.
                shelf.pages.toList().forEach { page -> page.look(shelf.newest) }
            }
        }
}

/** Which versions there are, and what each is for. */
private class Shelf {
    val all = mutableMapOf<Fingerprint, UiVersion>()

    /** The pages that are shown, each of which has all of its version stay. */
    val pages = mutableSetOf<OpenPage>()

    /** The version that the host has, as long as there is a link. */
    var named: UiVersion? = null

    /** The whole version that the host was last known to have. */
    var newest: UiVersion? = null

    fun findNewest() {
        newest = all.values.filter { it.number != null }.maxByOrNull { it.number ?: 0 }
    }

    /** Files of a version that is not whole come only from the host that has it. */
    fun forNewPage(): UiVersion? = newest ?: named?.takeIf { it.list != null && !it.over }

    /**
     * Takes out what is of no use any more. What is here of half a version is of use until the host
     * has another.
     */
    fun takeUseless(): List<UiVersion> =
        all.values
            .filter { it !== named && it !== newest && pages.none { page -> page.version === it } }
            .filter { it.number != null || named != null }
            .onEach { all.remove(it.fingerprint) }
}
