package dev.kauneckas.swarmed.hosts

import kotlin.math.abs
import kotlin.time.Duration.Companion.days

/**
 * Every host that has a file, as the files have them. It reads the disk and but for [forScreens] is for
 * one at a time.
 */
internal class Entries(
    private val files: HostFiles,
    /** Told when the disk did not take what is held: [saveHeld] is to be called again then. */
    private val isHeld: () -> Unit,
) {
    private val all = mutableMapOf<HostId, Entry>()

    /** The hosts whose entry is newer than their file. */
    private val unsaved = mutableSetOf<HostId>()

    val forScreens = AllHosts()

    /** Told of all entries whenever one of them has changed, beside [forScreens]. */
    private val told = mutableListOf<(Collection<Entry>) -> Unit>()

    /** Has [who] be told from now on. It is for before they are [loaded][load]. */
    fun tells(who: (Collection<Entry>) -> Unit) {
        told += who
    }

    /**
     * Reads the files, and ends each try to pair that began more than a week before [now]: the yes
     * it waited for would have been found out about by then.
     */
    fun load(now: Long) {
        files.read().associateByTo(all) { it.id }
        val old = all.values.filter { abs(now - it.askedAt) > WEEK }
        old.forEach { endTry(it.id) }
        // An older app deletes no file, whatever is left in it.
        all.values.filter { it.isOver }.forEach(::save)
        haveChanged()
    }

    operator fun get(id: HostId): Entry? = all[id]

    fun all(): List<Entry> = all.values.toList()

    /**
     * Whether it is on the disk now, or its file gone if nobody needs that any more. If not, everything
     * is as it was.
     */
    fun save(entry: Entry): Boolean {
        val isDone = if (entry.isOver) files.delete(entry.id) else files.write(entry)
        if (isDone) {
            if (entry.isOver) all.remove(entry.id) else all[entry.id] = entry
            unsaved -= entry.id
            haveChanged()
        }
        return isDone
    }

    /**
     * Goes by [entry] from now on, whether the disk takes it or not. If not, it gets there with
     * whatever is saved of the host next, or by [saveHeld].
     */
    fun hold(entry: Entry) {
        all[entry.id] = entry
        unsaved += entry.id
        haveChanged()
        if (!save(entry)) isHeld()
    }

    /** Tries once more to save what is only held, and says whether nothing of it is left. */
    fun saveHeld(): Boolean = unsaved.mapNotNull(all::get).filterNot(::save).isEmpty()

    /** Lets go of the key of a try that is over, and of a host that was only asked. */
    fun endTry(id: HostId) {
        val entry = all[id] ?: return
        val rest = entry.withoutTry()
        if (rest == null) {
            if (files.delete(id)) all.remove(id)
        } else if (entry.askedKey != null) {
            save(rest)
        }
    }

    /**
     * Whether a host but this one may have a key that would be lost if the one in the Keystore was
     * replaced: that of a pairing, or that of a try. A file that cannot be read may have one, and so may
     * what cannot even be listed.
     */
    fun othersMayHaveKey(id: HostId): Boolean {
        val others = all.values.filter { it.id != id }
        val isAnyRead = others.any { it.key != null || it.askedKey != null }
        return isAnyRead || !unread().without(id).isNone
    }

    /** The hosts that have a file of which nothing is in here. */
    fun unread(): UnreadHosts {
        val read = all.keys.map { it.hashed() }.toSet()
        return UnreadHosts(files.unread(read), read)
    }

    private fun haveChanged() {
        forScreens.are(all.values)
        told.forEach { it(all.values) }
    }

    private companion object {
        val WEEK = 7.days.inWholeMilliseconds
    }
}

/**
 * Those of the [entries] that the phone knows, for the user: not one that it was only asking to be
 * paired with, and not one that they removed.
 */
internal class KnownEntries(
    private val entries: Entries,
) {
    operator fun get(id: HostId): Entry? = entries[id]?.takeIf { it.isKnown }

    fun all(): List<Entry> = entries.all().filter { it.isKnown }

    /** The one to show, or null if the phone is paired with none. */
    fun lastShown(): Entry? = all().maxByOrNull { it.shown }

    fun nextShown(): Long = (lastShown()?.shown ?: 0) + 1

    /** The first colour that no host has, or that the fewest have. */
    fun freeColour(): HostColour {
        val taken = all().map { it.colour }
        return HostColour.entries.minBy { colour -> taken.count { it == colour } }
    }
}
