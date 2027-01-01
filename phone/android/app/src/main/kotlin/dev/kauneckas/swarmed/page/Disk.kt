package dev.kauneckas.swarmed.page

import android.util.Log
import org.json.JSONException
import java.io.DataOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.StandardOpenOption.READ

/** Ends the name of a file that is being written. */
internal const val BESIDE = ".new"

private const val STEP = 4_096
private const val BLANK = ' '.code.toByte()

/**
 * Puts [file] in its place with all that [content] writes, or leaves it as it is and gives false:
 * it is written beside first, so that whatever breaks that off, there is never a half of it.
 */
internal fun putInPlace(
    file: File,
    content: (DataOutputStream) -> Unit,
): Boolean {
    val beside = File(file.path + BESIDE)
    return try {
        file.parentFile?.mkdirs()
        FileOutputStream(beside).use {
            val buffered = DataOutputStream(it.buffered())
            content(buffered)
            buffered.flush()
            it.fd.sync()
        }
        beside.renameTo(file)
    } catch (error: IOException) {
        tell("A file could not be written", error)
        // On a full disk the half of it would only be in the way.
        beside.delete()
        false
    }
}

/** Has the disk keep the names in [folder], which a phone that loses its power may forget otherwise. */
internal fun syncNames(folder: File) {
    try {
        FileChannel.open(folder.toPath(), READ).use { it.force(true) }
    } catch (error: IOException) {
        tell("The names of some files may not be on the disk yet", error)
    }
}

/** What [read] gives, or null if there is nothing that can be read. */
internal fun <T> readOrNull(read: () -> T): T? =
    try {
        read()
    } catch (error: IOException) {
        tell("A file cannot be read", error)
        null
    } catch (error: JSONException) {
        tell("A file cannot be read", error)
        null
    }

/**
 * This text in JSON, made longer to full 4 KB by blanks at its end, which JSON does not mind: once it is
 * encrypted, its length would else say how much somebody wrote.
 */
internal fun String.padded(): ByteArray {
    val text = toByteArray()
    val length = (text.size + STEP - 1) / STEP * STEP
    return text.copyOf(length).also { it.fill(BLANK, text.size, length) }
}

/** Deletes [file] and all that is in it. It follows no link, so nothing goes that lies elsewhere. */
internal fun deleteAll(file: File) {
    if (!Files.isSymbolicLink(file.toPath())) file.listFiles()?.forEach(::deleteAll)
    file.delete()
}

/** By its kind alone, since the words of an exception have the path or what the file holds. */
private fun tell(
    what: String,
    why: Exception,
) {
    Log.w("Swarmed", "$what: ${why.javaClass.simpleName}")
}
