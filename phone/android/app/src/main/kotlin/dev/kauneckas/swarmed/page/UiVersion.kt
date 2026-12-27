package dev.kauneckas.swarmed.page

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.runBlocking

/**
 * One version of a host's UI: which of its files are here, and which one a page waits for.
 *
 * **A page gets nothing of it before it is settled:** before it is known that the root page and the
 * list are of this version, or that all of it is here from before.
 */
internal class UiVersion(
    val fingerprint: Fingerprint,
    val folder: VersionFolder,
) {
    private val stands = MutableStateFlow(Stands())

    /** The files that nobody fetches yet, and before all others those that a page waits for. */
    private val left = linkedSetOf<String>()
    private val wanted = linkedSetOf<String>()

    /** Its number among the whole versions, or null as long as it is not whole. */
    @Volatile
    var number: Long? = null

    /** How many pages use it. */
    var pages = 0

    /** The list, once the version is settled. */
    val list: FileList? get() = stands.value.list

    /** Whether files that are not here will not come: the host has another version, or the app stopped. */
    var over: Boolean
        get() = stands.value.over
        set(value) = stands.update { it.copy(over = value) }

    /** Looks at what an earlier start of the app left of it. */
    fun load() {
        folder.clear()
        folder.whole()?.let {
            settle(it.list)
            number = it.number
        }
    }

    /**
     * Whether [list] can be the one of this version. A page that has one of them already never gets
     * files by another.
     */
    fun takes(list: FileList): Boolean = this.list.let { it == null || it == list }

    /** From now on pages get files by [list], once each is here. The root page is. */
    fun settle(list: FileList) {
        val here = list.names.filter { folder.has(it, list) } + ROOT_PAGE
        synchronized(left) {
            left.clear()
            left += list.names - here.toSet()
        }
        stands.update { it.copy(list = list, here = here.toSet()) }
    }

    /** The file to fetch next, which nobody else gets then, or null if there is none left. */
    fun next(): String? =
        synchronized(left) {
            val name = wanted.find { it in left } ?: left.firstOrNull()
            name?.also(left::remove)
        }

    /** The file [name] is on the disk now, and is what the list says. */
    fun arrived(name: String) = stands.update { it.copy(here = it.here + name) }

    /** How many bytes all that is here has. */
    fun size(): Long = stands.value.here.sumOf(folder::size)

    /** Whether the version has a file by this [name]. */
    fun has(name: String): Boolean = name == ROOT_PAGE || list?.get(name) != null

    /**
     * Waits on this very thread until the file [name] is here, and has it fetched before the others.
     * False if it does not come any more, or once the page is [closed].
     */
    fun waitFor(
        name: String,
        closed: StateFlow<Boolean>,
    ): Boolean {
        if (name in stands.value.here) return true
        synchronized(left) { wanted += name }
        return runBlocking {
            combine(stands, closed) { now, gone ->
                if (name in now.here) true else false.takeIf { now.over || gone }
            }.first { it != null } == true
        }
    }

    private data class Stands(
        val list: FileList? = null,
        val here: Set<String> = emptySet(),
        val over: Boolean = false,
    )
}
