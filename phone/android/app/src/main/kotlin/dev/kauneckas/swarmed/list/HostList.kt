package dev.kauneckas.swarmed.list

import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.rust.Fit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * What the user does in the list of their hosts, which is the app's own screen
 * ([OwnScreen][dev.kauneckas.swarmed.page.OwnScreen]), and where in it they are.
 *
 * - **The app has it and no screen does,** as it has the pairing: what goes on ends as it should, also
 *   when Android makes the screen anew meanwhile.
 * - **It closes on another host only once that one's page is there.** Else the user would see the page
 *   of the host before it for a moment, right where they touch the screen.
 * - **Back closes one thing at a time:** the question, the host, and then the list.
 *
 * All of it is for the thread that draws, on which [scope] has to be.
 */
class HostList internal constructor(
    private val hosts: Hosts,
    private val pages: HostPages,
    private val scope: CoroutineScope,
    /** Which of the two has to be updated, by the protocol numbers that a host speaks. */
    internal val fit: (List<UInt>) -> Fit,
) {
    private val open = pages.ownScreen
    private val at = MutableStateFlow<OneHost?>(null)
    private val opens = MutableStateFlow<HostId?>(null)
    private var saving: Job? = null

    val all: StateFlow<List<KnownHost>> get() = hosts.all

    /** The hosts that the user removed, and that may still list the phone or are asked not to. */
    val removed: StateFlow<List<RemovedHost>> get() = hosts.removed.now

    /** The host whose own screen is open over the list, or null for the list itself. */
    val one: StateFlow<OneHost?> = at.asStateFlow()

    /** The host that the user chose, until it is there. */
    val opening: StateFlow<HostId?> = opens.asStateFlow()

    init {
        // Whoever comes back to it begins at the list, whatever led them away.
        scope.launch { open.isOpen.collect { if (!it) at.value = null } }
    }

    fun open() = open.opens()

    fun close() = open.closes()

    /** Shows this [host], and closes the list then. One at a time. */
    fun choose(host: HostId) {
        if (opens.value != null) return
        if (isShown(host)) return close()
        opens.value = host
        val isDone = MutableStateFlow(false)
        scope.launch {
            hosts.show(host)
            isDone.value = true
        }
        scope.launch {
            val isThere =
                combine(hosts.shown, pages.alive, isDone) { _, _, _ ->
                    when {
                        isShown(host) -> true.takeIf { hasItsPage() }

                        // It does nothing for a host that has revoked the phone just now.
                        isDone.value -> false

                        else -> null
                    }
                }.filterNotNull().first()
            if (isThere) close()
            opens.value = null
        }
    }

    private fun isShown(host: HostId): Boolean =
        hosts.shown.value.host
            ?.id == host

    /** Whether the pages have followed to the host that is shown. */
    private fun hasItsPage(): Boolean {
        val shown = hosts.shown.value as? Shown.OnHost
        val paired = shown?.host?.takeIf { it.stands == Stands.Paired }
        return pages.alive.value.shown
            ?.id == paired?.id
    }

    /** Opens the screen of this [host] alone. */
    fun look(host: KnownHost) {
        at.value = OneHost(host)
    }

    fun back() {
        val one = at.value ?: return close()
        when (one.unpairing) {
            Unpairing.Not -> save(leaves = one.notKept)
            Unpairing.Asked, Unpairing.NoRoom -> one.unpairing = Unpairing.Not
            Unpairing.GoesOn -> Unit
        }
    }

    /**
     * Keeps what the user chose for the host, and goes back to the list. If the phone cannot keep it,
     * the host's screen says so and stays, unless the user [leaves] all the same.
     */
    fun save(leaves: Boolean = false) {
        val one = at.value ?: return
        if (saving?.isActive == true) return
        saving =
            scope.launch {
                val isKept =
                    !one.isChanged ||
                        hosts.describe(one.host.id, one.name, one.colour) is Saved.Yes
                if (isKept || leaves) at.value = null else one.notKept = true
            }
    }

    /** Asks the user first. */
    fun unpair() {
        at.value?.unpairing = Unpairing.Asked
    }

    /** The user means it. */
    fun unpairNow() {
        val one = at.value ?: return
        if (one.unpairing == Unpairing.GoesOn) return
        one.unpairing = Unpairing.GoesOn
        scope.launch {
            if (hosts.unpair(one.host.id)) at.value = null else one.unpairing = Unpairing.NoRoom
        }
    }

    /** The user has read that this [host] may still list the phone. */
    fun knows(host: HostId) {
        scope.launch { hosts.removed.isRead(host) }
    }
}

/** The host that is shown, whether its key can be read or not. */
internal val Shown.host: KnownHost?
    get() =
        when (this) {
            is Shown.Loading, is Shown.Nobody -> null
            is Shown.OnHost -> host
            is Shown.KeyUnreadable -> host
        }
