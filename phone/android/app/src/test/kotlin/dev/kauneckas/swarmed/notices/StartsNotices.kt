package dev.kauneckas.swarmed.notices

import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import org.robolectric.RuntimeEnvironment

/** What the tests share that look at the notices on the screen: two hosts whose notices are on. */
internal open class StartsNotices(
    val hosts: ScriptedHosts = ScriptedHosts(),
) {
    val context: Application = RuntimeEnvironment.getApplication()
    val android: NotificationManager = context.getSystemService(NotificationManager::class.java)
    val studio = ScriptedHosts.host("Studio")
    val mac = KnownHost(HostId(ByteArray(32) { 8 }), "Mac", HostColour.Green, Stands.Paired)
    val disks = listOf(studio, mac).associate { it.id to MadeUpDisk() }

    /** What the page of a host says, while that counts. */
    val onPage = mutableMapOf<HostId, Set<Long>>()

    /** Which start of the phone it is. */
    var start = 1L
    val roses = waiting(12, WaitingKind.NeedsYou, "Water the roses", "garden" to "water")
    val hedge = waiting(15, WaitingKind.Failed, "Trim the hedge", "garden" to "trim")
    val fence = waiting(9, WaitingKind.Finished, "Paint the fence", null to "paint")

    init {
        for (host in listOf(studio, mac)) {
            hosts.knows(host)
            turnedOn(host)
        }
        hosts.kept.value = disks.mapValues { (_, disk) -> disk.by(Life()) }
    }

    fun turnedOn(host: KnownHost) {
        val place = Place(Instance(host.instance(), A_KEY), hostHas = HostHas.Yes)
        disks.getValue(host.id).now.value = KeptNotices(isOn = true, place = place)
    }

    /** What the app does with what comes, over what is on the screen and on the disk by now. */
    fun shows(beside: CoroutineDispatcher = Dispatchers.Unconfined) =
        ShowsNotices(hosts, Tray(context), onPage::get, { start }, beside)

    suspend fun ShowsNotices.says(
        said: Pushed,
        host: KnownHost = studio,
    ) = says(host.id, host.disk(), host.instance(), said)

    fun KnownHost.disk(): NoticesDisk = hosts.kept.value.getValue(id)

    fun KnownHost.instance() = "the instance of $name"

    fun waiting(
        session: Long,
        kind: WaitingKind,
        title: String,
        /** The repository, and the task in it. */
        place: Pair<String?, String>,
        quiet: Boolean = false,
    ): Waiting {
        val wait = Wait(session, kind, since = 1_000 + session)
        return Waiting(wait, title, place.first, place.second, quiet)
    }

    fun list(
        number: Long,
        vararg waits: Waiting,
        more: Long = 0,
    ) = Pushed.Waits(number, waits.toList(), more)

    /** All that is on the screen, the most pressing first, and what is over it before that. */
    fun onScreen(host: KnownHost? = null): List<Notification> =
        android.activeNotifications
            .filter { host == null || it.tag.startsWith(NoticeHost(host.id, "").hash) }
            .map { it.notification }
            .sortedBy { it.sortKey.orEmpty() }

    /** The user swipes away the one with this [title], or Android takes it as they turn its kind off. */
    fun isTakenAway(title: String) =
        android.activeNotifications
            .filter { it.notification.said().startsWith(title) }
            .forEach { android.cancel(it.tag, it.id) }

    /** What each of them says, but for its other side. */
    fun said(host: KnownHost? = null): List<String> = onScreen(host).map { it.said() }

    fun Notification.said(): String =
        listOf(Notification.EXTRA_TITLE, Notification.EXTRA_TEXT, Notification.EXTRA_SUB_TEXT)
            .mapNotNull { extras.getCharSequence(it)?.toString() }
            .joinToString(" | ")

    val Notification.isLine get() = flags and Notification.FLAG_GROUP_SUMMARY != 0

    /** A notice of a session says by this whether it is heard, and the line never is. */
    val Notification.hasSound get() =
        groupAlertBehavior == Notification.GROUP_ALERT_CHILDREN &&
            !isLine
}
