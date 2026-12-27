package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import java.io.File

/**
 * The files of one version of a host's UI on the phone's disk, in [folder].
 *
 * - **That the version is whole is written last,** with its list, once the disk has all of the names.
 *   It is deleted first. So half a version never passes for a whole one.
 * - **A file is named by a hash of its name,** so that no name of a host's becomes a path here.
 * - **What fails is a value.** Neither the log nor a text says which host, version or file it was.
 */
internal class VersionFolder(
    private val folder: File,
) {
    private val mark = File(folder, WHOLE)

    /** The list of the version and its number, or null unless all of its files are here. */
    fun whole(): Whole? {
        val whole = if (mark.isFile) readOrNull { Whole.read(mark.readText()) } else null
        return whole?.takeIf {
            size(ROOT_PAGE) > 0 &&
                it.list.names.all { name -> has(name, it.list) }
        }
    }

    /** Notes that all of [list] is here. Of all versions the one with the highest [number] is newest. */
    fun markWhole(
        list: FileList,
        number: Long,
    ): Boolean {
        syncNames(folder)
        val written = putInPlace(mark) { it.write(Whole(list, number).written()) }
        if (written) syncNames(folder)
        return written
    }

    /** Whether the file [name] is here just as [list] has it. */
    fun has(
        name: String,
        list: FileList,
    ): Boolean = KeptFile.look(fileOf(name))?.hash == list[name]

    /** How many bytes the file [name] has, or 0 if it is not here. */
    fun size(name: String): Long = KeptFile.look(fileOf(name))?.length ?: 0

    /** Keeps [answer] as the file [name]. False if it is not on the disk now. */
    fun keep(
        name: String,
        answer: Answer,
    ): Boolean = KeptFile.write(fileOf(name), answer)

    /** The file [name], or null if it is not here or cannot be read. */
    fun open(name: String): PageFile? = KeptFile.open(fileOf(name))

    /** Clears away what is left of a write that broke off. */
    fun clear() {
        folder
            .listFiles()
            .orEmpty()
            .filter { it.name.endsWith(BESIDE) }
            .forEach(File::delete)
    }

    fun delete() {
        mark.delete()
        deleteAll(folder)
    }

    private fun fileOf(name: String) = File(folder, sha256(name.toByteArray()))

    private companion object {
        /** The file that is there once all others are. */
        const val WHOLE = "whole"
    }
}

/** What says that a version is whole: its [number] on a line, and its [list] as the host sent it. */
internal class Whole(
    val list: FileList,
    val number: Long,
) {
    fun written(): ByteArray = "$number\n${list.written()}".toByteArray()

    companion object {
        /** Null if [text] is none, as another version of the app may have it. */
        fun read(text: String): Whole? {
            val number = text.substringBefore('\n').toLongOrNull()
            val list = FileList.read(text.substringAfter('\n').toByteArray())
            return if (number != null && list != null) Whole(list, number) else null
        }
    }
}
