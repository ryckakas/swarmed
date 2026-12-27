package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.HostFile.Companion.ASIDE
import dev.kauneckas.swarmed.hosts.HostFile.Companion.BESIDE
import java.io.File
import java.security.MessageDigest

/**
 * One [HostFile] for each host, in [folder], which has to be where no backup looks.
 *
 * **A file is named by a hash of the host's ID,** since a path stands in the texts of exceptions and
 * in Android's own logs.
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

    /** Whether it is on the disk now. If not, what was there before still is. */
    fun write(entry: Entry): Boolean {
        folder.mkdirs()
        return fileOf(entry.id).write(entry)
    }

    /** Whether it is gone. What it took the place of has that again. */
    fun delete(id: HostId): Boolean = fileOf(id).delete()

    private fun filesOn(ending: String): List<File> =
        folder.listFiles().orEmpty().filter { it.name.endsWith(ending) }

    private fun fileOf(id: HostId): HostFile {
        val hash = MessageDigest.getInstance("SHA-256").digest(id.bytes())
        return HostFile(File(folder, hash.joinToString("") { "%02x".format(it) } + ENDING))
    }

    private companion object {
        const val ENDING = ".json"
    }
}
