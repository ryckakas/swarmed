package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File

/**
 * The user's look for the pages of one host, in one [file] beside the versions of its UI.
 *
 * - **It is there before a page is:** [HostUi] loads it first, so the app's first word to a page never
 *   waits for the disk.
 * - **It goes with its host.** It is written only into a folder that is there, and never again once the
 *   host was [letGo]: the same host may be paired anew by then, with a folder of the same name.
 * - **It goes where a page never came to be seen,** since it may be what keeps it from that, and
 *   would do so at each start again ([forget]). The next page starts without one, and may give
 *   another.
 * - **What cannot be read is none,** as is a half of it. The next page then says it again.
 */
internal class KeptLook(
    private val file: File,
    /** Where the disk is written. */
    private val scope: CoroutineScope,
) {
    private val given = MutableStateFlow<PageLook?>(null)

    /** Held while the disk is written, so that nothing is any more once [letGo] has returned. */
    private val writing = Any()
    private var written: PageLook? = null
    private var isLetGo = false

    /** The look that a page of this host gave last, or null if there is none. */
    val now: StateFlow<PageLook?> = given.asStateFlow()

    /** Finds what an earlier start of the app left. It reads the disk, and comes before [keep]. */
    fun load() =
        synchronized(writing) {
            written = if (file.isFile) readOrNull(::read) else null
            given.value = written
        }

    /** Keeps [look] in place of the last one. It returns at once, and the disk has it later. */
    fun keep(look: PageLook) {
        given.value = look
        scope.launch { write() }
    }

    /** The next page has none, unless one is kept until then. It waits for the disk. */
    suspend fun forget() {
        given.value = null
        scope.launch { write() }.join()
    }

    /** Nothing is written any more from now on, whatever a page still says. It waits for the disk. */
    fun letGo() = synchronized(writing) { isLetGo = true }

    /** Has the disk as it is now, whatever came before: the last one alone, or none. */
    private fun write() =
        synchronized(writing) {
            val look = given.value
            when {
                // By now the file may be of the same host paired anew.
                isLetGo -> Unit

                look == null -> clear()

                !look.isSameAs(written) -> put(look)
            }
        }

    private fun clear() {
        file.delete()
        written = null
    }

    private fun put(look: PageLook) {
        if (file.parentFile?.isDirectory != true) return
        val bytes = textOf(look).toByteArray()
        if (putInPlace(file) { it.write(bytes) }) written = look
    }

    private fun read(): PageLook? {
        val fields = JSONObject(file.readText())
        return PageLook.of(fields.getString(TEXT), fields.optString(BACKGROUND))
    }

    private fun textOf(look: PageLook): String =
        json(look.text.length) {
            name(TEXT).value(look.text)
            if (look.background != null) name(BACKGROUND).value(look.background)
        }

    private companion object {
        const val TEXT = "text"
        const val BACKGROUND = "background"
    }
}
