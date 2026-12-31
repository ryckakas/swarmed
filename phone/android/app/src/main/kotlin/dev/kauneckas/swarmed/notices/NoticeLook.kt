package dev.kauneckas.swarmed.notices

import android.app.Notification
import android.content.Context
import android.text.BidiFormatter
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.shownName
import kotlin.time.Duration.Companion.seconds

/** The host that a notice is of. */
internal class NoticeHost(
    val id: HostId,
    /** What the user calls it. */
    val name: String,
) {
    /** What tells its notices from those of others. It does not say which host it is. */
    val hash: String = id.hashed()

    override fun toString(): String = "NoticeHost"
}

/**
 * How each notice looks.
 *
 * - **It has two sides.** The one with names is for the unlocked phone. The other has none, and stands on
 *   a locked one if the user has Android hide there what is private.
 * - **What others wrote is only read.** No notice has a button, and Android may not make one from the
 *   words: a title could have an address or a number that somebody wants pressed.
 * - **What is of a session does not go as it is pressed,** nor does the line over it. The user may turn back
 *   at the lock, and the host may not be reached. It goes as the session is open or waits no more ([ToShow]).
 */
internal class NoticeLook(
    private val context: Context,
    private val channels: NoticeChannels,
) {
    /** Of a session that waits. Without a sound it is in the list all the same, and nowhere else. */
    fun session(
        host: NoticeHost,
        post: Post,
    ): Notification {
        val waiting = post.waiting
        val wait = waiting.wait
        val words = NoticeWords.of(waiting, host.name)
        val kind = context.getString(wait.kind.words())
        val alone = context.getString(wait.kind.wordsAlone())
        val since = wait.since.seconds.inWholeMilliseconds
        return begun(channels.of(wait.kind), alone) { setWhen(since).setShowWhen(true) }
            .setContentTitle(words.title?.among() ?: kind)
            .says(listOfNotNull(kind, words.place()).joinToString(", "))
            .setSubText(words.host?.among())
            .setGroup(host.hash)
            // Whether this one is heard: the line of the group never is.
            .setGroupAlertBehavior(
                if (post.hasSound) {
                    Notification.GROUP_ALERT_CHILDREN
                } else {
                    Notification.GROUP_ALERT_SUMMARY
                },
            ).setSortKey("${wait.kind.ordinal} ${wait.since.toString().padStart(LONGEST, '0')}")
            .setContentIntent(NoticeTapped.leadsTo(context, host.hash, wait.session))
            .build()
    }

    /**
     * The line over the notices of a host. Where those are listed under it Android shows only its head, with
     * how many they are beside that, and cuts what is long. So the head has the host and no more than Android
     * does not know.
     */
    fun line(
        host: NoticeHost,
        counts: Counts,
    ): Notification {
        val count = counts.onScreen
        val name = host.called()
        val all = context.resources
        val title = all.getQuantityString(R.plurals.notices_wait, count, count, name)
        val more = counts.more.coerceIn(0, Int.MAX_VALUE.toLong()).toInt()
        val rest = if (more > 0) all.getQuantityString(R.plurals.notices_more, more, more) else null
        return begun(channels.ofAny(), context.getString(R.string.notices_wait_alone))
            .setContentTitle(title)
            .setContentText(rest)
            .setSubText(listOfNotNull(name, rest).joinToString(", "))
            .setGroup(host.hash)
            .setGroupSummary(true)
            .setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN)
            .setContentIntent(NoticeTapped.leadsTo(context, host.hash, null))
            .build()
    }

    /** Where nobody can tell what waits. */
    fun something(host: NoticeHost): Notification =
        ofHost(host, R.string.notices_something, R.string.notices_something_alone)

    /** What the user had the host send, to see that it comes. */
    fun sample(host: NoticeHost): Notification =
        ofHost(host, R.string.notices_sample, R.string.notices_sample_alone)

    private fun ofHost(
        host: NoticeHost,
        words: Int,
        wordsAlone: Int,
    ): Notification =
        begun(channels.ofAny(), context.getString(wordsAlone))
            .says(context.getString(words, host.called()))
            .setContentIntent(NoticeTapped.leadsTo(context, host.hash, null))
            // A press says that it was read, and there is no session that it could wait for.
            .setAutoCancel(true)
            .build()

    /** With its other side, which says [alone]. What names nothing is the same on [both]. */
    private fun begun(
        channel: String,
        alone: String,
        both: Notification.Builder.() -> Unit = {},
    ): Notification.Builder {
        val other = plain(channel).setContentTitle(alone).apply(both).build()
        return plain(channel)
            .apply(both)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(other)
    }

    private fun plain(channel: String) =
        Notification
            .Builder(context, channel)
            .setSmallIcon(R.drawable.notice)
            .setColor(context.getColor(R.color.focus))
            .setAllowSystemGeneratedContextualActions(false)

    /** All of [text] is there once the user pulls the notice open. */
    private fun Notification.Builder.says(text: String) =
        setContentText(text).setStyle(Notification.BigTextStyle().bigText(text))

    private fun NoticeWords.place(): String? =
        listOfNotNull(repository, task).joinToString(" / ") { it.among() }.ifEmpty { null }

    private fun NoticeHost.called(): String =
        shownName(name).ifEmpty { null }?.among()
            ?: context.getString(R.string.notices_unnamed_host)

    /** As it can stand among words of the app's own, whichever way round it is written. */
    private fun String.among(): String = BidiFormatter.getInstance().unicodeWrap(this)

    private companion object {
        /** The digits of the largest number, as Android sorts by the text. */
        const val LONGEST = 19
    }
}
