package dev.kauneckas.swarmed.hosts

import android.util.Log
import org.json.JSONException
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.channels.FileChannel
import java.nio.file.StandardOpenOption.READ

/**
 * The file of one host, at [file].
 *
 * - **It is written beside and then put in place,** so that whatever breaks a write off, the file is
 *   the old one or the new one.
 * - **One that cannot be read is left alone,** as it may be from a newer version of the app. A try to
 *   pair with that host sets it aside, and it has its place again, as it was, once no yes can come of
 *   the try any more. Only a yes puts an end to it. The profile in WebView that it named stays then:
 *   nobody can read which it is, and to delete each that no file names could hit another host whose
 *   file is only unreadable for now.
 */
internal class HostFile(
    private val file: File,
) {
    private val beside = File(file.path + BESIDE)
    private val aside = File(file.path + ASIDE)

    /** What it says, or nothing if this version cannot read it. */
    fun read(): Entry? =
        try {
            Entry.read(file.readText())
        } catch (error: IOException) {
            leftAlone(error)
        } catch (error: JSONException) {
            leftAlone(error)
        } catch (error: IllegalArgumentException) {
            leftAlone(error)
        }

    /** Whether it is on the disk now. If not, what was there before still is. */
    fun write(entry: Entry): Boolean =
        try {
            FileOutputStream(beside).use {
                it.write(entry.written().toByteArray())
                it.fd.sync()
            }
            val written = makesWay(entry) && beside.renameTo(file)
            if (written) settle(entry) else putBack()
            written
        } catch (error: IOException) {
            tell("A host could not be written", error)
            false
        }

    /** Whether it is gone. What it took the place of has that again. */
    fun delete(): Boolean = if (aside.isFile) aside.renameTo(file) else file.delete()

    /** Gives what was set aside its place, unless something has it. */
    fun putBack() {
        if (aside.isFile && !file.exists()) aside.renameTo(file)
    }

    /**
     * Sets aside what [entry] may not replace: a host that is only asked replaces nothing but one
     * like it, whether this version can read what is there or not. False if that cannot be done.
     */
    private fun makesWay(entry: Entry): Boolean {
        if (entry.stands != EntryStands.Asked || !file.exists()) return true
        return when (read()?.stands) {
            EntryStands.Asked -> true

            // What was set aside before is the host, and this what is left of a try.
            null -> aside.isFile || file.renameTo(aside)

            EntryStands.Paired, EntryStands.Unpaired -> file.renameTo(aside)
        }
    }

    /** Has the disk keep the new name, and lets go of what [entry] took the place of for good. */
    private fun settle(entry: Entry) {
        try {
            // Else a phone that loses its power may have the old name again.
            FileChannel.open(file.toPath().parent, READ).use { it.force(true) }
        } catch (error: IOException) {
            tell("The names of the hosts' files may not be on the disk yet", error)
        }
        if (entry.stands != EntryStands.Asked) aside.delete()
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

    companion object {
        /** Ends the name of a file that is being written. */
        const val BESIDE = ".new"

        /** Ends the name of a file that a try to pair took the place of. */
        const val ASIDE = ".aside"
    }
}
