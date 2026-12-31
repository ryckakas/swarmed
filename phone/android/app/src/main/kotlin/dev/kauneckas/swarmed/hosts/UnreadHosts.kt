package dev.kauneckas.swarmed.hosts

/**
 * The hosts that have a file which the app has not read since it started. The disk may have failed for a
 * moment, or a newer version of the app wrote it. So nothing that may be theirs is to go: a later start may
 * read it.
 *
 * Each is named by its [HostId.hashed].
 */
class UnreadHosts(
    /** Null if the files cannot be listed. */
    private val names: Set<String>?,
    /** Those that were read. So they are none of these, also where nothing can be listed. */
    private val read: Set<String>,
) {
    /** Whether every host that has a file was read. */
    val isNone: Boolean get() = names?.isEmpty() == true

    /** Whether the host of this [name] may be one of them. */
    fun mayHave(name: String): Boolean = if (names == null) name !in read else name in names

    fun without(id: HostId): UnreadHosts = UnreadHosts(names?.minus(id.hashed()), read)
}
