package dev.kauneckas.swarmed.hosts

import android.util.Log
import org.json.JSONException
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest

/**
 * One file for each host, in [folder], which has to be where no backup looks.
 *
 * - **A file is named by a hash of the host's ID,** since a path stands in the texts of exceptions
 *   and in Android's own logs.
 * - **It is written beside and then put in place,** so that whatever breaks a write off, the file is
 *   the old one or the new one.
 * - **One that cannot be read is left alone,** as it may be from a newer version of the app. Its
 *   place is taken only once the user pairs with that host again.
 */
internal class HostFiles(
    private val folder: File,
) {
    /** All that can be read. It clears away what a write left that broke off. */
    fun read(): List<Entry> {
        val files = folder.listFiles().orEmpty()
        files.filter { it.name.endsWith(BESIDE) }.forEach(File::delete)
        return files.filter { it.name.endsWith(ENDING) }.mapNotNull(::entryIn)
    }

    /** Whether it is on the disk now. If not, what was there before still is. */
    fun write(entry: Entry): Boolean {
        val file = fileOf(entry.id)
        val beside = File(folder, file.name + BESIDE)
        return try {
            folder.mkdirs()
            FileOutputStream(beside).use {
                it.write(entry.written().toByteArray())
                it.fd.sync()
            }
            beside.renameTo(file)
        } catch (error: IOException) {
            tell("A host could not be written", error)
            false
        }
    }

    /** Whether it is gone. */
    fun delete(id: HostId): Boolean = fileOf(id).delete()

    private fun entryIn(file: File): Entry? =
        try {
            Entry.read(file.readText())
        } catch (error: IOException) {
            leftAlone(error)
        } catch (error: JSONException) {
            leftAlone(error)
        } catch (error: IllegalArgumentException) {
            leftAlone(error)
        }

    private fun leftAlone(why: Exception): Entry? {
        tell("A host's file cannot be read and is left alone", why)
        return null
    }

    /** By its kind alone, since the words of an exception may hold what the file does. */
    private fun tell(
        what: String,
        why: Exception,
    ) {
        Log.w("Swarmed", "$what: ${why.javaClass.simpleName}")
    }

    private fun fileOf(id: HostId): File {
        val hash = MessageDigest.getInstance("SHA-256").digest(id.bytes())
        return File(folder, hash.joinToString("") { "%02x".format(it) } + ENDING)
    }

    private companion object {
        const val ENDING = ".json"
        const val BESIDE = ".new"
    }
}
