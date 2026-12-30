package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.shownName

/** What the user is to know the [host] by, as they have it on the screen. It is kept once they are done. */
open class KnownBy(
    val host: KnownHost,
) {
    var name by mutableStateOf(host.name)
    var colour: HostColour by mutableStateOf(host.colour)

    /** Whether the phone could not keep what was chosen. */
    var notKept by mutableStateOf(false)

    val isChanged: Boolean get() = shownName(name) != host.name || colour != host.colour

    /** Whether one more of [all] looks the same, so that the user could take one for the other. */
    fun isTakenIn(all: List<KnownHost>): Boolean {
        val called = shownName(name)
        return all.any { it.id != host.id && it.name == called && it.colour == colour }
    }
}
