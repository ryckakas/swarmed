package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Standing

/**
 * What the user is to see of a host: its page, or the app's own screen. [next] is the whole rule.
 *
 * - **At the start the page that is kept is there at once,** and says itself that it connects. But not
 *   without a network, and no longer than a while without a link: it has nothing in it then but empty
 *   places, and the app's own screen says what is the case.
 * - **From there only a link leads to the page.** So the two change places twice at most, and never go
 *   back and forth with each try.
 * - **Once a link was up the page stays,** with what was typed there, whatever becomes of the link. Only
 *   three things take it away: the host does not know the phone any more, the versions do not fit, or
 *   the app's own screen is open. Once that closes they are back on it, and nothing else does that.
 */
internal data class Sight(
    val turn: Turn = Turn.Start,
    /** Whether the page is to be loaded, seen or not. It lives on behind the app's own screen. */
    val isLoaded: Boolean = false,
    /** Whether the page is to be seen, as soon as it has drawn something. */
    val isPage: Boolean = false,
    /** Whether the page is to be seen as soon as the app's own screen, which is open, closes. */
    val leadsBack: Boolean = false,
    /** Whether it is time to say why there is no link. A first try that fails says little yet. */
    val saysWhy: Boolean = false,
) {
    /** Whose turn it is. */
    enum class Turn {
        /** Nothing is known yet: the page's if one is kept, and else the app's. */
        Start,

        /** The page's, until something definite takes it away. */
        Page,

        /** The app's, until a link is up. */
        Own,
    }

    /** All that it goes by. */
    data class Known(
        val link: Standing?,
        val network: Network,
        /** Whether there is a page to be loaded without a link. */
        val isKept: Boolean = false,
        /** Whether the user has waited for a first link for long enough. */
        val isLate: Boolean = false,
        /** Whether the app's own screen is open: see [OwnScreen]. */
        val isAsked: Boolean = false,
    )

    fun next(now: Known): Sight {
        val turn = turn.next(now)
        val isPaired = now.link != Standing.Over(ReachFailed.NotPaired)
        // Until Android has said how the network is. That takes a moment, and no page draws faster.
        val isAtOnce = turn == Turn.Start && now.isKept && now.network is Network.There
        val isPages = turn == Turn.Page || isAtOnce
        return Sight(
            turn = turn,
            isLoaded = isPaired && (isLoaded || isPages || now.isKept),
            isPage = isPages && !now.isAsked,
            leadsBack = isPages && now.isAsked,
            saysWhy = turn == Turn.Page || now.isLate,
        )
    }

    private fun Turn.next(now: Known): Turn =
        when {
            now.link is Standing.Up -> Turn.Page

            now.link is Standing.Over -> Turn.Own

            this != Turn.Start -> this

            // They were on the page, and find it again however long they stay away from it. The app's own
            // screen can also be open over a page that they have not seen yet.
            now.isAsked && isPage -> Turn.Page

            now.isLate || now.network == Network.None -> Turn.Own

            else -> this
        }
}
