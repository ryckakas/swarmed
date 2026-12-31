package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HOST_NAME_LENGTH
import dev.kauneckas.swarmed.hosts.cutTo
import dev.kauneckas.swarmed.hosts.inOneLine
import dev.kauneckas.swarmed.hosts.shownName
import dev.kauneckas.swarmed.rust.Waiting

/**
 * What others wrote that stands in the notice of a session: an agent may have chosen the title, and the
 * host's user the rest.
 *
 * - **Each is one plain line,** without what shows nothing or changes how the text beside it is read. All
 *   else stays as it is, also what reads like an address: most titles have a sign that no list of
 *   harmless ones would let through. So whoever shows one sees to it that nothing in it can be pressed.
 * - **What has nothing left to show is null,** and the notice says something else in its place, or
 *   nothing. There is no empty text here.
 */
internal class NoticeWords private constructor(
    val title: String?,
    /** Null for a chat too, which has none. */
    val repository: String?,
    /** That of the task, or of the chat. */
    val task: String?,
    val host: String?,
) {
    override fun toString(): String = "NoticeWords"

    companion object {
        /** The words for this [waiting] session, on the host that the user knows as [host]. */
        fun of(
            waiting: Waiting,
            host: String,
        ): NoticeWords =
            NoticeWords(
                title = waiting.title.plain(LONGEST),
                repository = waiting.repository?.plain(LONGEST_BEFORE_ANOTHER),
                task = waiting.task.plain(LONGEST),
                host = shownName(host).ifEmpty { null },
            )

        private fun String.plain(length: Int): String? =
            inOneLine(this).cutTo(length).ifEmpty { null }
    }
}

/**
 * As long as a host makes any name in a push (`crates/protocol/src/shown.rs`), so nothing is lost of what
 * a true one sends. Where there is less room Android shows the beginning of it.
 */
private const val LONGEST = HOST_NAME_LENGTH

/**
 * The repository stands before the task in one line. So a long one leaves room for the beginning of the
 * task, which says more.
 */
private const val LONGEST_BEFORE_ANOTHER = 24
