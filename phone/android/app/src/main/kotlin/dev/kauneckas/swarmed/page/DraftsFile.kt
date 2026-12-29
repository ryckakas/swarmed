package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KeySafe
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import kotlin.time.Duration.Companion.days

/**
 * The one file that has the [Draft]s of a [host], in [folder], where its page's files are too. It is
 * for one thread at a time.
 *
 * - **All of it is encrypted,** the names of the places and the times too, and made longer to full
 *   4 KB before that. What is left to see is that there is such a text, about how much, and when it last
 *   changed. Without any there is no file.
 * - **It is of one [pairing],** which is in its name and in what it is encrypted for. An app that is
 *   killed between unpairing and pairing anew keeps the folder, and what lies there of the pairing
 *   before is deleted and never read ([clearsOthers]).
 */
internal class DraftsFile(
    private val folder: File,
    host: HostId,
    /** The profile of WebView's that the page is in, which is new with each pairing. */
    pairing: String,
    private val safe: KeySafe,
) {
    private val file = File(folder, NAME + sha256(pairing.toByteArray()))
    private val beside = File(file.path + BESIDE)
    private val boundTo = host.bytes() + pairing.toByteArray()

    /** [KeySafe.keysMade] as it was read or written last. */
    @Volatile
    private var keys = 0

    val isThere: Boolean get() = file.exists()

    /** Whether there was no other key since it was read or written: then it can still be read. */
    val isOfThisKey: Boolean get() = keys == safe.keysMade

    /** Deletes what is there of another pairing, and what was left half written. */
    fun clearsOthers() =
        folder
            .listFiles()
            .orEmpty()
            .filter { it.isOfDrafts() && it != file }
            .forEach(::deleteAll)

    /** What is in it, or null if it cannot be read, be it for now or for good. */
    fun read(): List<Draft>? {
        val made = safe.keysMade
        val found =
            readOrNull {
                safe.open(file.readBytes(), boundTo)?.let { draftsIn(String(it)) }
            }
        if (found != null) keys = made
        return found
    }

    /** Puts [drafts] in its place. If that fails it is as it was. */
    fun put(drafts: Collection<Draft>): Boolean {
        if (!folder.isDirectory) return false
        // Before it is encrypted: if there is another key right after, it is only written once more.
        val made = safe.keysMade
        val sealed = safe.seal(padded(textOf(drafts).toByteArray()), boundTo)
        val isDone = sealed != null && putInPlace(file) { it.write(sealed) }
        if (isDone) keys = made
        return isDone
    }

    /** Deletes it, and says whether it is gone. */
    fun delete(): Boolean {
        beside.delete()
        return file.delete() || !file.exists()
    }

    /** Has the disk know which file is there now, also if the phone loses its power right after. */
    fun syncs() = syncNames(folder)

    private fun textOf(drafts: Collection<Draft>): String =
        json(drafts.sumOf { it.text.length }) {
            name(FORMAT).value(FORMAT_NUMBER)
            name(DRAFTS).beginArray()
            for (draft in drafts) {
                beginObject()
                name(PLACE).value(draft.place)
                name(TEXT).value(draft.text)
                name(CHANGED_AT).value(draft.changedAt)
                endObject()
            }
            endArray()
        }

    /** With the blanks at its end that JSON does not mind. */
    private fun padded(text: ByteArray): ByteArray {
        val length = (text.size + STEP - 1) / STEP * STEP
        return text.copyOf(length).also { it.fill(BLANK, text.size, length) }
    }

    private fun draftsIn(text: String): List<Draft> {
        val fields = JSONObject(text)
        // A newer app wrote it, and this one would misread the rest.
        if (fields.getLong(FORMAT) != FORMAT_NUMBER) throw JSONException("another format")
        val drafts = fields.getJSONArray(DRAFTS)
        return List(drafts.length()) {
            val draft = drafts.getJSONObject(it)
            Draft(draft.getString(PLACE), draft.getString(TEXT), draft.getLong(CHANGED_AT))
        }
    }

    companion object {
        /** A text goes once nobody has changed it for so long. */
        val LONGEST_KEPT = 90.days

        private const val NAME = "drafts-"
        private const val FORMAT = "format"
        private const val FORMAT_NUMBER = 1L
        private const val DRAFTS = "drafts"
        private const val PLACE = "place"
        private const val TEXT = "text"
        private const val CHANGED_AT = "changed_at"
        private const val STEP = 4_096
        private const val BLANK = ' '.code.toByte()

        private fun File.isOfDrafts() = name.startsWith(NAME)

        /** Whether what was changed [at] this time is too old by [now]. */
        fun isTooOld(
            at: Long,
            now: Long,
        ): Boolean = now - at > LONGEST_KEPT.inWholeMilliseconds

        /**
         * Deletes the file in [folder] if all in it is too old. It goes by when that was written, and
         * does not open it: this is for a host that nobody shows. A file from later than [now] is taken
         * for one of now, and noted as such, or a clock that was wrong once would keep it for years.
         */
        fun oldGoes(
            folder: File,
            now: Long,
        ) = folder.listFiles().orEmpty().filter { it.isOfDrafts() }.forEach {
            val written = it.lastModified()
            when {
                // Android could not say.
                written == 0L -> Unit

                written > now -> it.setLastModified(now)

                isTooOld(written, now) -> it.delete()
            }
        }
    }
}
