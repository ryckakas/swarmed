package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * What the disk has of the [Draft]s of one host, and what the user has to know of that. What is called
 * here waits for the disk, but for what they press.
 *
 * **A text that stays after it was sent is worse than one that is lost:** the user would send it again.
 * So where the disk cannot be written, the file goes if it still has something that is gone, or if a
 * press waits. Else it stays: it is only older, and has the texts of the other sessions.
 */
internal class DraftsDisk(
    private val file: DraftsFile,
    /** Where the disk is written. */
    private val scope: CoroutineScope,
) {
    /** Whether the phone keeps what is typed. */
    enum class Keeps {
        Yes,

        /** The last try to write it failed. */
        No,

        /** The same, and the user has read that. */
        NoAsKnown,
    }

    /** What the disk is to have. */
    class Wanted(
        val now: Map<String, Draft>,
        /** Whether a press waits for that. */
        val forPress: Boolean,
    )

    /** Held while the disk is read or written, so that neither happens once [letGo] has returned. */
    private val writing = Any()

    /** What is in the file, by its place, whatever was tried since. */
    @Volatile
    private var written = emptyMap<String, Draft>()

    /** Whether the disk knows of the last file after a loss of power, too. */
    @Volatile
    private var isSynced = true

    /** Whether there is a file that could not be read. */
    private var hasUnread = false
    private var isLetGo = false
    private val lost = MutableStateFlow(false)
    private val works = MutableStateFlow(Keeps.Yes)

    /**
     * Whether there was something that cannot be read any more. The file stays until the user [knowsLost]
     * or something new is kept, since the Keystore can fail for a moment: the next start may read it.
     */
    val isLost: StateFlow<Boolean> = lost.asStateFlow()

    val keeps: StateFlow<Keeps> = works.asStateFlow()

    /**
     * What an earlier start of the app left. Once this was [letGo] there is nothing, and no file is
     * touched: the host may be paired anew by then, and what lies there is of that pairing.
     */
    fun load(): Map<String, Draft> =
        synchronized(writing) {
            if (isLetGo) return emptyMap()
            file.clearsOthers()
            val found = if (file.isThere) file.read() else emptyList()
            hasUnread = found == null
            lost.value = hasUnread
            written = found.orEmpty().associateBy { it.place }
            written
        }

    /** Whether it has all of [now] and nothing else, for sure. */
    fun has(now: Map<String, Draft>): Boolean = isInFile(now) && isSynced

    /**
     * Has it as this one [wants], who is asked once it is their turn, or as it was where that fails: then
     * without what is gone, and without anything if it is for a press. [begins] is called before it
     * writes something.
     */
    fun write(
        wants: () -> Wanted,
        begins: () -> Unit,
    ) = synchronized(writing) {
        val wanted = wants()
        val (now, forPress) = wanted.now to wanted.forPress
        if (!isLetGo && !isInFile(now)) {
            begins()
            val mustGo = forPress || written.values.any { now[it.place]?.since !== it.since }
            val isDone = puts(now) || (mustGo && deletes() && puts(now))
            // That something can be deleted does not say that it can be written.
            if (now.isNotEmpty() || !isDone) notes(isDone)
        }
        if (!isLetGo && forPress && !isSynced) {
            file.syncs()
            isSynced = true
        }
    }

    /** The user has read that something is lost. It returns at once. */
    fun knowsLost() {
        lost.value = false
        scope.launch {
            synchronized(writing) { if (hasUnread && !isLetGo) hasUnread = !file.delete() }
        }
    }

    /** The user has read that the phone does not keep what is typed. It is said again if it did since. */
    fun knowsNotKept() = works.update { if (it == Keeps.No) Keeps.NoAsKnown else it }

    /** Nothing is read or written any more from now on. */
    fun letGo() = synchronized(writing) { isLetGo = true }

    /**
     * Whether the file has [now] and can be read. One key is for all hosts: once a text of another one
     * led to a new key, this file has to be written again, or it would be lost at the next start.
     */
    private fun isInFile(now: Map<String, Draft>): Boolean =
        now == written && (now.isEmpty() || file.isOfThisKey)

    /** Whether the disk has [now]. If not, it is as it was. */
    private fun puts(now: Map<String, Draft>): Boolean =
        if (now.isEmpty()) deletes() else file.put(now.values).also { if (it) isNow(now) }

    private fun deletes(): Boolean = file.delete().also { if (it) isNow(emptyMap()) }

    private fun isNow(there: Map<String, Draft>) {
        // First of all, or a press could find what is there now with the word on what was there before.
        isSynced = false
        written = there
        hasUnread = false
    }

    private fun notes(isDone: Boolean) =
        works.update {
            when {
                isDone -> Keeps.Yes
                it == Keeps.Yes -> Keeps.No
                else -> it
            }
        }
}
