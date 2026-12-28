package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.HostFile.Companion.ASIDE
import dev.kauneckas.swarmed.hosts.HostFile.Companion.BESIDE
import java.io.File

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
