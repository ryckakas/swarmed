package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.MayAsk
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart.UNDISPATCHED
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.launch

/**
 * What one page asks of its host, from its hello until the page is gone. It is for one thread at a
 * time.
 *
 * - **A press goes on to its end,** whatever becomes of the page that made it. So it is [app]'s, and
 *   the page only waits for it. Everything else ends as soon as nobody waits for it.
 * - **Nothing goes out twice.** Each ask leads to one request.
 * - **What is over is forgotten,** so whatever the page still says of it is passed over.
 */
internal class Asks(
    /** The link there is now, which may be another one than when the page was loaded. */
    private val host: () -> MayAsk,
    private val room: Room,
    /** Ends with the page. */
    private val page: CoroutineScope,
    /** Goes on when the page has ended. */
    private val app: CoroutineScope,
    private val standing: TellsStanding,
    private val post: (String) -> Unit,
) {
    private val open = mutableMapOf<Long, Open>()

    /** One that waits for its answer, under the number that its page gave it. */
    private inner class Open(
        val id: Long,
        val wants: Wants,
        pieces: Long,
        val share: Room.Share,
    ) {
        val body = Body(pieces, share)
        val delivery = Delivery(id, post)

        /** Null as long as its body comes, and it is not sent. */
        private var job: Job? = null

        fun goes() {
            // Undispatched, so that it begins at once, and ends in here also if it is cancelled first.
            job =
                page.launch(start = UNDISPATCHED) {
                    try {
                        comesTo(this@Open)
                    } finally {
                        open.remove(id, this@Open)
                        if (wants.press == null) share.ends()
                    }
                }
        }

        fun ends() {
            open.remove(id, this)
            val going = job
            if (going == null) share.ends() else going.cancel()
        }
    }

    fun takes(says: PageSays.OfAnAsk) {
        val ask = open[says.id]
        when (says) {
            is PageSays.Ask -> begins(says)
            is PageSays.Piece -> ask?.let { gathers(it, says) }
            is PageSays.Took -> ask?.delivery?.took(says.pieces)
            is PageSays.Stop -> ask?.ends()
            is PageSays.BrokenAsk -> fails(says.id)
            is PageSays.BrokenPiece -> if (ask?.body?.isWhole == false) fails(says.id)
        }
    }

    /** The page is gone, or began anew. */
    fun end() = open.values.toList().forEach(Open::ends)

    private fun begins(ask: PageSays.Ask) {
        val wants = ask.wants()
        val share = room.share()
        when {
            // Two asks of one number cannot be told apart, so neither of them gets an answer.
            wants == null || ask.id in open -> {
                share?.ends()
                fails(ask.id)
            }

            share == null -> {
                refuses(ask.id, wants)
            }

            else -> {
                val one = Open(ask.id, wants, ask.pieces, share)
                open[ask.id] = one
                if (one.body.isWhole) one.goes()
            }
        }
    }

    private fun gathers(
        ask: Open,
        piece: PageSays.Piece,
    ) {
        if (ask.body.isWhole) return
        when (ask.body.takes(piece)) {
            Body.Now.Coming -> Unit
            Body.Now.Whole -> ask.goes()
            Body.Now.Broken -> fails(ask.id)
            Body.Now.TooLarge -> refuses(ask.id, ask.wants)
        }
    }

    private fun fails(id: Long) {
        open[id]?.ends()
        post(AppSays.failed(id))
    }

    /** The app has no room for it, and nothing of it was sent. */
    private fun refuses(
        id: Long,
        wants: Wants,
    ) {
        if (wants.press == null) return fails(id)
        open[id]?.ends()
        page.launch(start = UNDISPATCHED) { Delivery(id, post).whole(noRoom()) }
    }

    private suspend fun comesTo(ask: Open) =
        when (val wants = ask.wants) {
            is Wants.Events -> {
                listens(ask)
            }

            is Wants.Listing -> {
                val asked = room.listing { host().ask(Request.listing().atMost(it)) }
                gives(ask, answerTo(asked, named = false))
            }

            is Wants.CameOf -> {
                val came = room.question { host().cameOf(wants.press) }
                gives(ask, answerTo(came))
            }

            is Wants.Call -> {
                val call = Request.call(wants.command, ask.body.taken())
                val press = wants.press
                val answer =
                    if (press == null) {
                        answerTo(room.call { host().ask(call.atMost(it)) }, named = false)
                    } else {
                        presses(ask, call.withPress(press))
                    }
                gives(ask, answer)
            }
        }

    /** The press itself goes on when this is cancelled. */
    private suspend fun presses(
        ask: Open,
        call: Request,
    ): Answer? {
        val pressed =
            app.async(start = UNDISPATCHED) {
                try {
                    room.press { host().ask(call.atMost(it)) }
                } finally {
                    ask.share.ends()
                }
            }
        val asked = pressed.await() ?: return noRoom()
        if (asked is AskFailed.NotSent) standing.untilGone()
        return answerTo(asked, named = true)
    }

    /** Has the page get [answer], or hear that there is none. */
    private suspend fun gives(
        ask: Open,
        answer: Answer?,
    ) {
        if (answer == null) return ask.delivery.fails()
        val fits = room.holding(answer.body.size) { ask.delivery.whole(answer) }
        if (fits) return
        val instead =
            when (ask.wants) {
                is Wants.CameOf -> answerTo(CameOf.TooLarge)
                else -> answerTo(AskFailed.TooLarge, named = ask.wants.press != null)
            }
        if (instead == null) ask.delivery.fails() else ask.delivery.whole(instead)
    }

    /** The host tells its events once, so whoever listened on this page before hears no more. */
    private suspend fun listens(ask: Open) {
        val before = open.values.find { it.wants is Wants.Events && it !== ask }
        if (before != null) fails(before.id)
        var why: AskFailed? = null
        room.listening {
            host().events.collect { heard ->
                when (heard) {
                    is Heard.Line -> ask.delivery.line(heard.json)
                    is AskFailed -> why = heard
                }
            }
        }
        ask.delivery.ends(why)
    }
}
