package dev.kauneckas.swarmed.rust

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers

/**
 * Where what a host answered is copied out of Rust, into the app's own memory: one answer at a time,
 * since each may have many megabytes.
 *
 * [Kept.ask] and [Kept.cameOf] see to that themselves, and only the copying waits for its turn: any
 * number of asks may wait for their host. **Whoever has a limit for all answers together calls them
 * from in here, and counts what came before it leaves.** Then no second answer is copied before the
 * first is counted or dropped, since a call that is in here already goes on without a new turn.
 */
val copiesOneByOne: CoroutineDispatcher = oneByOne()

private fun oneByOne(beside: CoroutineDispatcher = Dispatchers.Default): CoroutineDispatcher =
    beside.limitedParallelism(1)

/** What the app asks of a host. It has none of the headers of the page that wanted it. */
class Request private constructor(
    val what: What,
    val press: Press?,
    /** How many bytes the answer may have, or null for as many as a phone has room for. */
    val atMost: Long?,
) {
    /** The same request under the name of the press that made it, so that it is done only once. */
    fun withPress(press: Press): Request = Request(what, press, atMost)

    /**
     * The same request, whose answer may have at most this many [bytes], unpacked. A longer one is
     * [AskFailed.TooLarge]. What a phone has room for, for all answers that arrive together, stays the
     * limit all the same.
     */
    fun atMost(bytes: Long): Request {
        require(bytes >= 0) { "No answer has fewer than no bytes" }
        return Request(what, press, bytes)
    }

    override fun toString(): String = "Request"

    /** One of the kinds of request there are. */
    sealed interface What {
        class File(
            val path: String,
        ) : What

        class View(
            val path: String,
        ) : What

        data object Listing : What

        class Call(
            val command: String,
            val arguments: ByteArray,
        ) : What
    }

    companion object {
        /** For one of the files of the host's UI. The path begins with a slash. */
        fun file(path: String): Request = Request(What.File(path), null, null)

        /** For a document of an agent's, by the path of its address. */
        fun view(path: String): Request = Request(What.View(path), null, null)

        /** For what the host serves: its commands, its run and where agents' documents are. */
        fun listing(): Request = Request(What.Listing, null, null)

        /** For [command] to be run, with its [arguments] in JSON. */
        fun call(
            command: String,
            arguments: ByteArray,
        ): Request = Request(What.Call(command, arguments), null, null)
    }
}

/** The name of one press, by which it is done only once and can be asked after. It is no secret. */
data class Press(
    /** Made up for this press alone, at random: 16 to 64 of ASCII's letters, digits and signs. */
    val key: String,
    /** The host's run that the press is meant for, as [Request.listing] names it. */
    val run: String,
)

/** What a host answered, unpacked. */
class Answer(
    /** How it went, by HTTP's numbers. A refusal says why in its [body], for the user. */
    val status: Int,
    /** The headers the page is to have with it. */
    val headers: Map<String, String>,
    val body: ByteArray,
) {
    override fun toString(): String = "Answer($status)"
}

/** What came of [Kept.ask]. */
sealed interface Asked {
    class Answered(
        val answer: Answer,
    ) : Asked
}

/** Something from [Kept.events]: a line, or as the last why there are none. */
sealed interface Heard {
    /** One event as the host wrote it, an object in JSON. */
    class Line(
        val json: String,
    ) : Heard {
        override fun toString(): String = "Line"
    }
}

/** Why there is no answer. Each says whether what was asked for is done. */
sealed interface AskFailed :
    Asked,
    Heard {
    /** **Not done:** it was not sent, or not all of it. The user may press again. */
    data object NotSent : AskFailed

    /** **Done or not:** all of it was sent, and nobody can say what came of it. */
    data object NoAnswer : AskFailed

    /** **Not done,** and it will not be: the host had not seen the press. */
    data object NotDone : AskFailed

    /** **Done,** or refused as it was run: the host no longer keeps what it answered. */
    data object AnswerGone : AskFailed

    /** The phone was revoked. **The app forgets what it holds of the host.** */
    data object NotPaired : AskFailed

    /**
     * **Done:** the answer is larger than a phone has room for beside the others that arrive, or than
     * [Request.atMost].
     */
    data object TooLarge : AskFailed

    /** **Done or not:** this version cannot read the answer. */
    data object NotUnderstood : AskFailed

    /** The host refuses to tell its events. The app keeps everything and may try again. */
    class Refused(
        /** The status, by HTTP's numbers. */
        val status: Int,
        /** Why, in the host's words for the user. */
        val error: String,
    ) : AskFailed {
        override fun toString(): String = "Refused($status)"
    }
}

/**
 * What came of a press, from [Kept.cameOf]. Beside [Broke], which says nothing of the press.
 *
 * Apart from [AskFailed], since the same word would mean another thing here: that the question was
 * not sent says nothing of the press.
 */
sealed interface CameOf {
    /** **Done,** or refused as it was run: this is what it was answered. */
    class Done(
        val answer: Answer,
    ) : CameOf

    /** **Not done,** and it will not be, also if it arrives after all. */
    data object NotDone : CameOf

    /** **Done,** or refused as it was run: the host no longer keeps what it answered. */
    data object AnswerGone : CameOf

    /** **Done:** what it was answered is larger than a phone has room for. */
    data object TooLarge : CameOf

    /** **Nobody knows, and nobody will:** the press was meant for another run of the host. */
    data object AnotherRun : CameOf

    /** The phone was revoked. **The app forgets what it holds of the host.** */
    data object NotPaired : CameOf

    /** Not known yet: the question was not sent. The app may ask again. */
    data object NotSent : CameOf

    /** Not known yet: the question got no answer. The app may ask again. */
    data object NoAnswer : CameOf

    /** Not known: this version cannot read the answer. */
    data object NotUnderstood : CameOf

    /** Not known: the host refuses to say. With the status 503 it cannot now: ask again. */
    class Refused(
        /** The status, by HTTP's numbers. */
        val status: Int,
        /** Why, in the host's words for the user. */
        val error: String,
    ) : CameOf {
        override fun toString(): String = "Refused($status)"
    }
}
