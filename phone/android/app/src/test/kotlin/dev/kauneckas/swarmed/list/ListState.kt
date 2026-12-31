package dev.kauneckas.swarmed.list

import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.HostSaid
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.hosts.speaks
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.Side
import kotlinx.coroutines.flow.MutableStateFlow

/** A screen that there is because the phone knows several hosts, for the tests of what has room. */
class ListState(
    val name: String,
    /** Of the words that are its last. */
    val last: String,
    /** The buttons that are in sight at all times. The others are among the words. */
    val actions: List<String>,
    /** Whether the lock's row is among the words. */
    val hasLock: Boolean = false,
    /** Gets there, from wherever the app is. */
    val begins: ScriptedApp.() -> Unit,
)

private val question = listOf("Unpair", "Cancel")

/** The longest that each of them can be. */
val listStates =
    listOf(
        ListState(
            "the list",
            "swarmed device revoke",
            listOf("Pair with another host"),
            hasLock = true,
        ) {
            knowsSeveral()
        },
        ListState(
            "a host",
            "close the app in the list of recent apps",
            listOf("Try again", "Done", "Unpair"),
        ) {
            knowsSeveral()
            list.look(shownHost)
        },
        ListState("the question", "What was begun on the host goes on.", question) {
            knowsSeveral()
            list.look(shownHost)
            list.unpair()
        },
        ListState("no room", "then unpair again", question) {
            knowsSeveral()
            hosts.keeps = false
            list.look(shownHost)
            list.unpair()
            list.unpairNow()
        },
        ListState(
            "the start after the last host",
            "The host shows it when it asks",
            listOf("Scan a code", "Paste a code"),
        ) {
            hosts.all.value = emptyList()
            hosts.shown.value = Shown.Nobody
            hosts.gone.value = listOf(gone)
        },
    )

/** The longest of the words on its version are those for a host that has to be updated in time. */
private val shownHost =
    ScriptedHosts.host("Studio").copy(
        said = HostSaid("0.4.41", Fit.Behind(Side.Host).speaks()),
        reached = 1_700_000_000_000,
    )
private val gone = RemovedHost(id(3), "A computer in the attic", HostColour.Berry, isAsked = false)

/** Several that may still list the phone, of which the app's screens say so in the longest words. */
internal val someMayList = listOf(gone, gone.copy(id = id(4)))

private fun id(byte: Byte) = HostId(ByteArray(32) { byte })

private fun ScriptedApp.knowsSeveral() {
    val more =
        listOf("Mac" to Stands.Paired, "Attic" to Stands.NotPaired).mapIndexed {
            index,
            (name, stands),
            ->
            KnownHost(id((index + 8).toByte()), name, HostColour.Green, stands)
        }
    hosts.all.value = more + shownHost
    hosts.gone.value = listOf(gone)
    // It has the longest words that there are, and "Try again" as well.
    hosts.shown.value = Shown.OnHost(shownHost, MutableStateFlow(Broke("link.rs:12")))
    list.open()
}

/** As the app is before the first of them. */
fun ScriptedApp.knowsNoHost() {
    pages.ownScreen.closes()
    hosts.shown.value = Shown.Nobody
    hosts.all.value = emptyList()
    hosts.gone.value = emptyList()
    hosts.keeps = true
}
