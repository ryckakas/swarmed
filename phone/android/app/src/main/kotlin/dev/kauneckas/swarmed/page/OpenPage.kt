package dev.kauneckas.swarmed.page

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * One page that is shown, from when it is loaded until it is gone or loads itself again. All it gets
 * is of one version, and that stays on the phone for as long.
 *
 * - **[newer] and [cutOff] are how things stand, and no events:** who looks late, as for a page that
 *   was in the background, finds the same.
 * - **A page that loads itself again is another one:** open that first, then [close] this one.
 */
class OpenPage internal constructor(
    internal val version: UiVersion,
    /** Called when a file is not here that has to be. */
    private val lacks: (UiVersion) -> Unit,
    /** Called once, when the page is closed. */
    private val gone: (OpenPage) -> Unit,
) : AutoCloseable {
    private val closed = MutableStateFlow(false)
    private val givesWay = MutableStateFlow<String?>(null)
    private val broken = MutableStateFlow(false)

    /** The fingerprint of the UI that the page is loaded from. */
    val ui: String = version.fingerprint.hex

    /**
     * The fingerprint of another version that this page should give way to, or null if there is none.
     * All of that version is here, and a new page gets it.
     */
    val newer: StateFlow<String?> = givesWay.asStateFlow()

    /**
     * Whether files of this page did not come and will not: it was loaded before all of its version
     * was here, and then the host had another one, or the app stopped fetching. It stays true. Load a
     * new page as soon as [HostUi.opens] says that there is one, whatever is in this one.
     */
    val cutOff: StateFlow<Boolean> = broken.asStateFlow()

    /**
     * The file at [path], as the page asks for it: with a leading slash, which alone is the root
     * page. Null if this version has no such file, or if it does not come any more.
     *
     * **It may block for as long as the file is on its way,** also while the link to the host is
     * lost, until [close]. So it is for a thread that may wait, as WebView's own for requests may.
     */
    fun file(path: String): PageFile? {
        val name = if (path == "/") ROOT_PAGE else path.removePrefix("/")
        val comes = !closed.value && version.has(name) && version.waitFor(name, closed)
        if (!comes) return null
        return version.folder.open(name).also { if (it == null) lacks(version) }
    }

    /** The page is gone: whatever of it still waits for a file gets none. */
    override fun close() {
        if (closed.compareAndSet(expect = false, update = true)) gone(this)
    }

    /** Has the page know how things stand, with [newest] as the newest whole version. */
    internal fun look(newest: UiVersion?) {
        givesWay.value = newest?.fingerprint?.hex?.takeIf { it != ui }
        if (version.over && version.number == null) broken.value = true
    }
}
