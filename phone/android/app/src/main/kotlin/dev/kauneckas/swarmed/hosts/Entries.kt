package dev.kauneckas.swarmed.hosts

import kotlinx.coroutines.flow.StateFlow
import kotlin.math.abs
import kotlin.time.Duration.Companion.days

/**
 * Every host that has a file, as the files have them. It reads the disk and but for [now] is for one at
 * a time.
 */
internal class Entries(
    private val files: HostFiles,
) {
    private val all = mutableMapOf<HostId, Entry>()

    /** The hosts whose entry is newer than their file. */
    private val unsaved = mutableSetOf<HostId>()

    private val screens = AllHosts()

    /** What [known] gives, for the screens. */
    val now: StateFlow<List<KnownHost>> = screens.now

    /**
     * Reads the files, and ends each try to pair that began more than a week before [now]: the yes
     * it waited for would have been found out about by then.
     */
    fun load(now: Long) {
        files.read().associateByTo(all) { it.id }
        val old = all.values.filter { abs(now - it.askedAt) > WEEK }
        old.forEach { endTry(it.id) }
        screens.are(known())
    }

    operator fun get(id: HostId): Entry? = all[id]

    /** The host, unless the phone was only asking to be paired with it. */
    fun known(id: HostId): Entry? = all[id]?.takeIf { it.stands != EntryStands.Asked }

    /** All of those. */
    fun known(): List<Entry> = all.keys.mapNotNull(::known)

    /** Whether it is on the disk now. If not, everything is as it was. */
    fun save(entry: Entry): Boolean {
        val written = files.write(entry)
        if (written) {
            all[entry.id] = entry
            unsaved -= entry.id
            screens.are(known())
        }
        return written
    }

    /**
     * Goes by [entry] from now on, and says whether it is on the disk too. If not, it gets there with
     * whatever is saved of the host next, or by [saveHeld].
     */
    fun hold(entry: Entry): Boolean {
        all[entry.id] = entry
        unsaved += entry.id
        screens.are(known())
        return save(entry)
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

    /** The one to show, or null if the phone is paired with none. */
    fun lastShown(): Entry? = known().maxByOrNull { it.shown }

    fun nextShown(): Long = (lastShown()?.shown ?: 0) + 1

    /** The first colour that no host has, or that the fewest have. */
    fun freeColour(): HostColour {
        val taken = known().map { it.colour }
        return HostColour.entries.minBy { colour -> taken.count { it == colour } }
    }

    private companion object {
        val WEEK = 7.days.inWholeMilliseconds
    }
}
