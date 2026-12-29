package dev.kauneckas.swarmed.list

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.pairing.KnownBy

/** The screen of one host of the list, as the user has it: what they chose there, and how far they are. */
class OneHost(
    host: KnownHost,
) : KnownBy(host) {
    var unpairing by mutableStateOf(Unpairing.Not)
        internal set
}

/** Where the user is with unpairing a host. */
enum class Unpairing {
    Not,

    /** They are asked whether they mean it. */
    Asked,

    GoesOn,

    /** The phone could not save it, so nothing was changed. They are asked still. */
    NoRoom,
}
