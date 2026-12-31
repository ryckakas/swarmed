package dev.kauneckas.swarmed.hosts

import android.util.Log
import dev.kauneckas.swarmed.hosts.HostFile.Companion.ASIDE
import dev.kauneckas.swarmed.hosts.HostFile.Companion.BESIDE
import java.io.File
import java.io.IOException
import java.nio.file.DirectoryIteratorException
import java.nio.file.Files
import java.nio.file.NoSuchFileException

/**
 * One [HostFile] for each host, in [folder], which has to be where no backup looks. It is named by
 * [HostId.hashed].
 */
internal class HostFiles(
    private val folder: File,
) {
    /**
     * All that can be read, but for what is set aside. It clears away what a write left that broke
     * off, and puts back what one had set aside by then.
     */
    fun read(): List<Entry> {
        filesOn(BESIDE).forEach(File::delete)
        filesOn(ASIDE).forEach { HostFile(File(it.path.removeSuffix(ASIDE))).putBack() }
        return filesOn(ENDING).mapNotNull { HostFile(it).read() }
    }

    /**
     * The names of all hosts that have a file, whatever is in it, or null if they cannot be listed. One
     * that is set aside, or was not written to its end, counts too.
     */
    fun names(): Set<String>? = listed()?.map(::hostOf)?.toSet()

    /**
     * Those of the [names] that have a file which nobody has read, where these are the ones that were
     * [read]. A try to pair sets aside what it cannot read, and what is read then is only the try's own.
     */
    fun unread(read: Set<String>): Set<String>? =
        listed()
            ?.filter { it.endsWith(ASIDE) || hostOf(it) !in read }
            ?.map(::hostOf)
            ?.toSet()

    private fun hostOf(file: String): String = file.substringBefore('.')

    /** Every file there is, or null if nobody can say. */
    private fun listed(): List<String>? =
        try {
            Files.newDirectoryStream(folder.toPath()).use { files ->
                files.map { it.fileName.toString() }
            }
        } catch (_: NoSuchFileException) {
            // Nobody was ever asked.
            emptyList()
        } catch (error: IOException) {
            notListed(error)
        } catch (error: DirectoryIteratorException) {
            notListed(error)
        }

    /** By its kind alone, since the words of an exception may name a file. */
    private fun notListed(why: Exception): List<String>? {
        Log.w("Swarmed", "The hosts' files cannot be listed: ${why.javaClass.simpleName}")
        return null
    }

    /** Whether it is on the disk now. If not, what was there before still is. */
    fun write(entry: Entry): Boolean {
        folder.mkdirs()
        return fileOf(entry.id).write(entry)
    }

    /** Whether it is gone. What it took the place of has that again. */
    fun delete(id: HostId): Boolean = fileOf(id).delete()

    private fun filesOn(ending: String): List<File> =
        folder.listFiles().orEmpty().filter { it.name.endsWith(ending) }

    private fun fileOf(id: HostId) = HostFile(File(folder, id.hashed() + ENDING))

    private companion object {
        const val ENDING = ".json"
    }
}
