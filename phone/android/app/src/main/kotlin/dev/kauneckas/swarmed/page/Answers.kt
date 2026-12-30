package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf

/*
 * What a page gets for what came of its asks. Null is `failed`: no answer comes.
 *
 * **A press that is told wrongly is done twice.** So "not done" is said only where that is certain,
 * and so is that the host has got it. Where nobody knows, the page gets no answer, and says so to the
 * user or asks after the press.
 */

/** What the page gets for an ask of the host, which was a press if it is [named]. */
internal fun answerTo(
    asked: Asked,
    named: Boolean,
): Answer? =
    when (asked) {
        is Asked.Answered -> {
            asked.answer
        }

        is AskFailed.NotSent, is AskFailed.NotDone -> {
            if (named) refusal(NOT_DONE, "void") else null
        }

        is AskFailed.AnswerGone -> {
            if (named) refusal(ANSWER_GONE, "answer_gone") else null
        }

        is AskFailed.TooLarge -> {
            if (named) refusal(TOO_LARGE, "answer_gone") else null
        }

        is AskFailed.NoAnswer,
        is AskFailed.NotUnderstood,
        is AskFailed.NotPaired,
        is AskFailed.Refused,
        is Broke,
        -> {
            null
        }
    }

/** What the page gets for asking after a press. Without an answer it asks again for a while. */
internal fun answerTo(came: CameOf): Answer? =
    when (came) {
        is CameOf.Done -> {
            done(came.answer)
        }

        is CameOf.NotDone -> {
            cameOf("not_done")
        }

        // The host has got it either way, and nobody can say what it answered.
        is CameOf.AnswerGone, is CameOf.TooLarge -> {
            cameOf("answer_gone")
        }

        is CameOf.AnotherRun -> {
            cameOf("another_run")
        }

        // The page asks again after 503. Any other status says that nobody will ever know.
        is CameOf.Refused -> {
            refused(came.status, came.error)
        }

        // The same question would come to the same.
        is CameOf.NotUnderstood -> {
            refused(BAD_GATEWAY, NOT_UNDERSTOOD)
        }

        is CameOf.NotSent, is CameOf.NoAnswer, is CameOf.NotPaired, is Broke -> {
            null
        }
    }

/** What the page gets for a press of which nothing was sent, since the app has no room for it. */
internal fun noRoom(): Answer = refusal(NO_ROOM, "void")

/** A refusal with words for the user, as the host writes them. */
internal fun refused(
    status: Int,
    error: String,
): Answer = answer(status, json { name("error").value(error) })

private fun refusal(
    error: String,
    press: String,
): Answer =
    answer(
        CONFLICT,
        json {
            name("error").value(error)
            name("press").value(press)
        },
    )

private fun cameOf(press: String): Answer = answer(OK, json { name("press").value(press) })

/** As the host says it. What the press was answered is JSON already and goes in as it is. */
private fun done(answer: Answer): Answer {
    val begins = """{"press":"done","status":${answer.status},"answer":""".toByteArray()
    // Written once, since it may be as large as all that the phone has room for.
    val body = begins.copyOf(begins.size + answer.body.size + 1)
    answer.body.copyInto(body, begins.size)
    body[body.lastIndex] = '}'.code.toByte()
    return Answer(OK, HEADERS, body)
}

private fun answer(
    status: Int,
    body: String,
) = Answer(status, HEADERS, body.toByteArray())

private const val OK = 200
private const val CONFLICT = 409
private const val BAD_GATEWAY = 502
private val HEADERS = mapOf("Cache-Control" to "no-store", "Content-Type" to "application/json")

private const val NOT_DONE =
    "This did not reach the host, so it was not done. Do it again if you still want it."
private const val NO_ROOM =
    "Too much is under way in the app, so this was not sent. Do it again if you still want it."
private const val ANSWER_GONE =
    "This was done already. What the host answered then is no longer kept."
private const val TOO_LARGE =
    "This was done already. What the host answered is more than this phone has room for."
private const val NOT_UNDERSTOOD =
    "This version of the app cannot read what the host says of this."
