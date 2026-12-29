package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.NoLink
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart.UNDISPATCHED
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * What one page asks of its host, from its hello until the page is gone. It is for one thread at a
 * time.
 *
 * - **A press goes on to its end,** whatever becomes of the page that made it. So it is [app]'s, and
 *   the page only waits for it. Everything else ends as soon as nobody waits for it.
 * - **Nothing goes out twice.** Each ask leads to one request.
 * - **What is over is forgotten,** so whatever the page still says of it is passed over.
 * - **Without a link nothing is held.** The page of a host that is not shown has none ([NoLink]), and
 *   goes on asking. What it waited for ends as the link goes ([linkGone]), and what it asks from then
 *   on ends at once. Its events alone wait for the next link: to be told no would have it ask for them
 *   again and again.
 */
internal class Asks(
    /** With the link there is now, which may be another one than when the page was loaded. */
    private val host: StateFlow<Shown.OnHost>,
    private val room: Room,
    /** Ends with the page. */
    private val page: CoroutineScope,
    /** Goes on when the page has ended. */
    private val app: CoroutineScope,
    private val standing: TellsStanding,
    private val post: (String) -> Unit,
) {
    private val open = mutableMapOf<Long, Open>()
    private val link get() = host.value.asks

    /** One that waits for its answer, under the number that its page gave it. */
    private inner class Open(
        val id: Long,
        val wants: Wants,
        pieces: Long,
        val share: Room.Share,
    ) {
        val body = Body(pieces, share)
        val delivery = Delivery(id, post)

        /** Whether the page was told that no answer comes, since the link was gone. */
        var isGivenUp = false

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

    /**
     * There is no link any more. What was under way over it has no answer, so nobody knows what became
     * of a press, and the page can ask after it once there is a link again.
     */
    fun linkGone() =
        open.values.filter { it.wants !is Wants.Events }.forEach {
            it.isGivenUp = true
            fails(it.id)
        }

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
                gives(ask) { place ->
                    val asked =
                        room.listing { place.ask { link.ask(Request.listing().atMost(it)) } }
                    answerTo(asked, named = false)
                }
            }

            is Wants.CameOf -> {
                gives(ask) { place ->
                    room.question { place.cameOf { link.cameOf(wants.press) } }
                }
            }

            is Wants.Call -> {
                val call = Request.call(wants.command, ask.body.taken())
                val press = wants.press
                gives(ask) { place ->
                    if (press == null) {
                        val asked = room.call { place.ask { link.ask(call.atMost(it)) } }
                        answerTo(asked, named = false)
                    } else {
                        presses(ask, call.withPress(press), place)
                    }
                }
            }
        }

    /**
     * The press itself goes on when this is cancelled. But one that was still to be sent as the link
     * went is not sent over the next: the page may have asked after it by then, and heard that it was
     * not done.
     */
    private suspend fun presses(
        ask: Open,
        call: Request,
        place: Room.Place,
    ): Answer? {
        val pressed =
            app.async(start = UNDISPATCHED) {
                try {
                    room.press {
                        val over = if (ask.isGivenUp) NoLink else link
                        place.ask { over.ask(call.atMost(it)) }
                    }
                } finally {
                    ask.share.ends()
                }
            }
        val asked = pressed.await() ?: return noRoom()
        if (asked is AskFailed.NotSent) standing.untilGone()
        return answerTo(asked, named = true)
    }

    /** Has the page get what [comes] to its place, or hear that there is none. */
    private suspend fun gives(
        ask: Open,
        comes: suspend (Room.Place) -> Answer?,
    ) {
        val place = room.Place()
        try {
            val answer = comes(place)
            if (answer == null) ask.delivery.fails() else ask.delivery.whole(answer)
        } finally {
            place.ends()
        }
    }

    /** The host tells its events once, so whoever listened on this page before hears no more. */
    private suspend fun listens(ask: Open) {
        val before = open.values.find { it.wants is Wants.Events && it !== ask }
        if (before != null) fails(before.id)
        var why: AskFailed? = null
        room.listening {
            val linked = host.first { it.asks !== NoLink }
            linked.asks.events.collect { heard ->
                when (heard) {
                    is Heard.Line -> ask.delivery.line(heard.json)
                    is AskFailed -> why = heard
                }
            }
        }
        ask.delivery.ends(why)
    }
}
