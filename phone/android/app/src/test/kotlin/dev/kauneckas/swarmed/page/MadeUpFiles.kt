package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.hosts.Stands
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Delay
import kotlinx.coroutines.InternalCoroutinesApi
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.test.TestDispatcher
import java.io.File
import kotlin.coroutines.CoroutineContext

/** The files of the hosts' pages as a test has them, over a Keystore and a clock that are its own. */
class MadeUpFiles {
    val safe = MadeUpSafe()

    /** The time, in milliseconds since 1970. It is that of the computer, as that of its files is. */
    var now = System.currentTimeMillis()

    fun inside(
        folder: File,
        disk: CoroutineDispatcher,
    ) = PageFiles(folder, disk, safe) { now }

    /** What was typed on the page of [host] and not sent, as the disk has it in this [folder]. */
    internal fun typed(
        folder: File,
        host: KnownHost,
    ): Map<String, String> =
        DraftsFile(File(folder, PageFiles.nameOf(host.id)), host.id, host.profile, safe)
            .read()
            .orEmpty()
            .associate { it.place to it.text }

    companion object {
        /** A host that the phone is paired with, which only its [id] and its [profile] count of. */
        fun host(
            id: HostId,
            profile: String = "a profile",
        ) = KnownHost(id, "Studio", HostColour.Blue, Stands.Paired, profile)
    }
}

/** A disk that does nothing more once it [holds], until it [goesOn]. */
@OptIn(InternalCoroutinesApi::class)
class HeldDisk(
    private val disk: TestDispatcher,
) : CoroutineDispatcher(),
    // Else what waits for a while would do so by the computer's clock.
    Delay by disk {
    private val waiting = mutableListOf<() -> Unit>()
    private var isHeld = false

    /** How much of it waits to be done. */
    val waits get() = waiting.size

    fun holds() {
        isHeld = true
    }

    fun goesOn() {
        isHeld = false
        waiting.forEach { it() }
        waiting.clear()
    }

    override fun dispatch(
        context: CoroutineContext,
        block: Runnable,
    ) {
        if (isHeld) waiting += { disk.dispatch(context, block) } else disk.dispatch(context, block)
    }
}
