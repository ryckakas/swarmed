package dev.kauneckas.swarmed.lock

import dev.kauneckas.swarmed.page.putInPlace
import dev.kauneckas.swarmed.page.readOrNull
import dev.kauneckas.swarmed.page.syncNames
import org.json.JSONException
import org.json.JSONObject
import org.json.JSONTokener
import java.io.File

/** What the app keeps of its lock from one start to the next. */
internal data class KeptSwitch(
    val isOn: Boolean = true,
    /** Whether the user has read that the phone has no screen lock, and what that means. */
    val knowsNoScreenLock: Boolean = false,
)

/**
 * The lock's switch, in one small [file] on the phone's disk.
 *
 * - **The lock is on unless the file says that it is off,** in the one way that this class writes it. So
 *   it is on where there is no file yet, and where a file is damaged.
 * - **What a newer app has in there as well stays,** as in a host's file. Of a damaged one nothing does.
 * - **Each write changes one thing,** and takes the other as the file has it.
 *
 * All of it reads or writes the disk, so none is for the main thread.
 */
internal class SwitchFile(
    private val file: File,
) {
    fun read(): KeptSwitch =
        with(fields()) {
            KeptSwitch(
                isOn = opt(LOCK) != OFF,
                knowsNoScreenLock = opt(KNOWS_NO_SCREEN_LOCK) == true,
            )
        }

    /** Whether that is on the disk now. If not, what was there before still is. */
    fun turns(isOn: Boolean): Boolean = puts(LOCK, if (isOn) ON else OFF)

    /** The same for whether the user [knows] that the phone has no screen lock. */
    fun keepsNoScreenLock(knows: Boolean): Boolean = puts(KNOWS_NO_SCREEN_LOCK, knows)

    private fun puts(
        name: String,
        value: Any,
    ): Boolean {
        val written = fields().put(name, value).toString().toByteArray()
        val isPut = putInPlace(file) { it.write(written) }
        // Else a phone that loses its power may have the old one again.
        if (isPut) file.parentFile?.let(::syncNames)
        return isPut
    }

    private fun fields(): JSONObject =
        (if (file.isFile) readOrNull { whole(file.readText()) } else null) ?: JSONObject()

    /** Android's own reading stops where an object ends, whatever comes after it. */
    private fun whole(text: String): JSONObject {
        val tokens = JSONTokener(text)
        val fields = tokens.nextValue() as? JSONObject
        if (fields == null || tokens.nextClean() != END) throw JSONException("not one object")
        return fields
    }

    /** What the file calls each thing in it. None of these words ever changes. */
    private companion object {
        const val LOCK = "lock"
        const val ON = "on"
        const val OFF = "off"
        const val KNOWS_NO_SCREEN_LOCK = "knowsNoScreenLock"

        /** What the reader gives where there is nothing any more. */
        const val END = '\u0000'
    }
}
