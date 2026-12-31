package dev.kauneckas.swarmed.notices

import android.app.Activity
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.SwarmedApp

/**
 * Where a pressed notice leads. It has no picture of its own: it notes what was pressed, opens the app
 * and is gone.
 *
 * It is there because [MainActivity] looks at no intent, since any app can send it one. Only the app and
 * its own notices reach this, and nobody can change what they carry. That is not much either: which host
 * by what its file is named by, and the number of a session.
 */
class NoticeTapped : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val host = intent.getStringExtra(HOST)
        val session = intent.getLongExtra(SESSION, 0).takeIf { it > 0 }
        if (host != null) (application as SwarmedApp).tapped(Tapped(host, session))
        // As its icon does. But what lies over the app's own screen, such as Google's scanner, goes.
        startActivity(
            Intent(this, MainActivity::class.java)
                .setAction(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        )
        finish()
    }

    companion object {
        private const val HOST = "host"
        private const val SESSION = "session"

        /** For a notice of this [host], by [NoticeHost.hash], and of this [session] if it is of one. */
        internal fun leadsTo(
            context: Context,
            host: String,
            session: Long?,
        ): PendingIntent {
            val intent =
                Intent(context, NoticeTapped::class.java)
                    // Android takes two for the same that differ only in what they carry.
                    .setIdentifier("$host $session")
                    .putExtra(HOST, host)
            if (session != null) intent.putExtra(SESSION, session)
            return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE)
        }
    }
}

/** What the user pressed. It is no data class: the same pressed twice is two. */
internal class Tapped(
    /** By [NoticeHost.hash]. */
    val host: String,
    /** Null for what is of no session, such as the line over all of a host. */
    val session: Long?,
) {
    override fun toString(): String = "Tapped"
}
