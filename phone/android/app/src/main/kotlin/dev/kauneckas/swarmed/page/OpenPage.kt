package dev.kauneckas.swarmed.page

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapNotNull

/**
 * One page that is shown, from when it is loaded until it is gone or loads itself again. All it gets
 * is of one version, and that stays on the phone for as long.
 *
 * A page that loads itself again is another one: open that first, then [close] this one.
 */
class OpenPage internal constructor(
    private val version: UiVersion,
    newest: StateFlow<UiVersion?>,
    /** Called when a file is not here that has to be. */
    private val lacks: (UiVersion) -> Unit,
    /** Called once, when the page is closed. */
    private val gone: (UiVersion) -> Unit,
) : AutoCloseable {
    private val closed = MutableStateFlow(false)

    /** The fingerprint of the UI that the page is loaded from. */
    val ui: String = version.fingerprint.hex

    /**
     * The fingerprint of another version that this page should give way to, each time there is one.
     * All of that version is here by then, and a new page gets it. Whoever begins to listen late
     * still hears of the last one.
     */
    val newer: Flow<String> =
        newest
            .mapNotNull { it?.fingerprint?.hex }
            .map { hex -> hex.takeIf { it != ui } }
            .distinctUntilChanged()
            .mapNotNull { it }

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
        if (closed.compareAndSet(expect = false, update = true)) gone(version)
    }
}
