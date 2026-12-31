package dev.kauneckas.swarmed.notices

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import dev.kauneckas.swarmed.rust.WaitingKind

/**
 * The kinds of notices as Android's settings list them, where the user turns each on and off, and says
 * whether it has a sound. They are the same for all hosts.
 *
 * What the user chose there is Android's, and stays whatever is said here at a later start. So is the
 * name in [id], which never changes.
 */
internal class NoticeChannels(
    context: Context,
    private val android: NotificationManager,
) {
    init {
        val all =
            WaitingKind.entries.map {
                NotificationChannel(it.id(), context.getString(it.called()), it.importance())
            }
        android.createNotificationChannels(all)
    }

    /** What Android lets the app show just now. */
    fun lets(): AndroidLets {
        val all = WaitingKind.entries.toSet()
        // Else a host would send what nobody sees.
        val off = if (android.areNotificationsEnabled()) off() else all
        return AndroidLets(showAny = off != all, off)
    }

    fun of(kind: WaitingKind): String = kind.id()

    /** For what is of no kind: the most pressing one that is not off. */
    fun ofAny(): String = (WaitingKind.entries.find { it !in off() } ?: WaitingKind.NeedsYou).id()

    private fun off(): Set<WaitingKind> = WaitingKind.entries.filter { it.isOff() }.toSet()

    private fun WaitingKind.isOff(): Boolean =
        android.getNotificationChannel(id())?.importance == NotificationManager.IMPORTANCE_NONE

    private fun WaitingKind.id(): String =
        when (this) {
            WaitingKind.NeedsYou -> "needs-you"
            WaitingKind.Failed -> "failed"
            WaitingKind.Finished -> "finished"
        }

    /** The first two also show over whatever is on the screen. */
    private fun WaitingKind.importance(): Int =
        when (this) {
            WaitingKind.NeedsYou, WaitingKind.Failed -> NotificationManager.IMPORTANCE_HIGH
            WaitingKind.Finished -> NotificationManager.IMPORTANCE_DEFAULT
        }
}
