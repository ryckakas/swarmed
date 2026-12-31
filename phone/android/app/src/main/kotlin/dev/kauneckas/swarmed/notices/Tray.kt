package dev.kauneckas.swarmed.notices

import android.app.NotificationManager
import android.content.Context
import android.os.Bundle
import android.service.notification.StatusBarNotification

/**
 * The app's notices as Android has them on the screen, which is the only place that knows which are
 * there: the user swipes them away, and a restart of the phone takes all.
 *
 * Each session of each host has its own, so a new one takes the place of the old. Two and more of one host
 * stand under a line of their own.
 *
 * **Android takes some time to do what it is told,** and until then still names what goes. So what is
 * there after a change is made up of what was there and of the change.
 */
internal class Tray(
    context: Context,
) {
    private val android = context.getSystemService(NotificationManager::class.java)
    private val channels = NoticeChannels(context, android)
    private val look = NoticeLook(context, channels)

    fun lets(): AndroidLets = channels.lets()

    /** The sessions of this [host] that have a notice on the screen. */
    fun sessions(host: NoticeHost): Set<Long> = of(host).mapNotNull { it.session() }.toSet()

    /**
     * Does what [show] says for this [host]. [more] says how many more wait than have a notice then, of
     * how many it was before.
     */
    fun shows(
        host: NoticeHost,
        show: ToShow,
        more: (before: Long, onScreen: Set<Long>) -> Long,
    ) {
        val before = of(host)
        show.takesAway.forEach { android.cancel(host.tag(it), SESSION) }
        show.posts.forEach {
            android.notify(host.tag(it.waiting.wait.session), SESSION, look.session(host, it))
        }
        val there = before.mapNotNull { it.session() }
        val posted = show.posts.map { it.waiting.wait.session }
        lines(host, before.find { it.id == LINE }, there - show.takesAway + posted, more)
    }

    /**
     * Has the line say what is there now. It goes with the last notice under it, and not before: Android
     * takes away with it all that is under it.
     */
    private fun lines(
        host: NoticeHost,
        line: StatusBarNotification?,
        onScreen: Collection<Long>,
        more: (before: Long, onScreen: Set<Long>) -> Long,
    ) {
        val sessions = onScreen.toSet()
        val before = line?.notification?.extras?.let(Counts::of)
        val now = Counts(sessions.size, more(before?.more ?: 0, sessions))
        val isWanted = line != null || now.onScreen > 1 || now.more > 0
        if (sessions.isEmpty()) {
            android.cancel(host.hash, LINE)
        } else if (isWanted && now != before) {
            val next = look.line(host, now)
            now.putInto(next.extras)
            android.notify(host.hash, LINE, next)
        }
    }

    /** Something waits on this [host], and nobody can tell what. */
    fun something(host: NoticeHost) = android.notify(host.hash, SOMETHING, look.something(host))

    fun somethingGoes(host: String) = android.cancel(host, SOMETHING)

    fun sample(host: NoticeHost) = android.notify(host.hash, SAMPLE, look.sample(host))

    /**
     * Takes away all of this [host]. Those of these [sessions] may have been posted just now, and so are not
     * among what Android names.
     */
    fun allGo(
        host: NoticeHost,
        sessions: Collection<Long>,
    ) {
        (sessions(host) + sessions).forEach { android.cancel(host.tag(it), SESSION) }
        listOf(LINE, SOMETHING, SAMPLE).forEach { android.cancel(host.hash, it) }
    }

    /**
     * Takes away the notices of every host that is not among these [hosts], and of every other session. It
     * leaves alone what [mayBe] of a host that nobody knows anything of.
     */
    fun keepsOnly(
        hosts: Map<String, Set<Long>>,
        mayBe: (host: String) -> Boolean,
    ) {
        android.activeNotifications
            .filter { it.id in ALL && !it.isOf(hosts[it.host()]) }
            .filterNot { mayBe(it.host().orEmpty()) }
            .forEach { android.cancel(it.tag, it.id) }
    }

    private fun StatusBarNotification.isOf(sessions: Set<Long>?): Boolean =
        when (id) {
            SESSION -> sessions != null && session() in sessions
            LINE -> !sessions.isNullOrEmpty()
            else -> sessions != null
        }

    private fun of(host: NoticeHost): List<StatusBarNotification> =
        android.activeNotifications.filter { it.host() == host.hash }

    private companion object {
        /** What is under one tag, each with a number that says what it is. */
        const val SESSION = 1
        const val LINE = 2
        const val SOMETHING = 3
        const val SAMPLE = 4
        val ALL = SESSION..SAMPLE
    }
}

/** What tells the notice of a [session] from all others. The two below read it. */
private fun NoticeHost.tag(session: Long) = "$hash $session"

private fun StatusBarNotification.host(): String? = tag?.substringBefore(' ')

/** Null for what is of no session. */
private fun StatusBarNotification.session(): Long? = tag?.substringAfter(' ', "")?.toLongOrNull()

/** What the line of a host says, which it has with it: nothing else knows how many more there were. */
internal data class Counts(
    val onScreen: Int,
    /** How many wait beside those. */
    val more: Long,
) {
    fun putInto(extras: Bundle) {
        extras.putInt(ON_SCREEN, onScreen)
        extras.putLong(MORE, more)
    }

    companion object {
        private const val ON_SCREEN = "dev.kauneckas.swarmed.on-screen"
        private const val MORE = "dev.kauneckas.swarmed.more"

        fun of(extras: Bundle) = Counts(extras.getInt(ON_SCREEN), extras.getLong(MORE))
    }
}
