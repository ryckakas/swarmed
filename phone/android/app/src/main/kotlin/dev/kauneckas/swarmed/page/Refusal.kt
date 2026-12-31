package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer

private const val OK = 200
private const val NOT_FOUND = 404
private const val SERVER_ERROR = 500
private val HEADER_NAME = Regex("[A-Za-z0-9-]+")

/** What a try ends with if [answer] does not hold the file [name], or null if it does. */
internal fun refusal(
    name: String,
    answer: Answer,
): Came? =
    when {
        answer.status >= SERVER_ERROR -> Came.Lost
        name == LIST_FILE && answer.isNoFile() -> Came.NoPage
        !answer.isWhole() -> Came.Unsettled
        else -> null
    }

/** Whether it is what was asked for, and no refusal, and all of it can be given to a page as it is. */
internal fun Answer.isWhole(): Boolean = status == OK && headers.all { it.canBeSent() }

/** The desktop app answers with its root page for a file that it does not have. */
private fun Answer.isNoFile(): Boolean =
    status == NOT_FOUND || typeIn(headers).orEmpty().startsWith("text/html")

/**
 * Whether a page can be given the header as it is. A file with one that is broken is refused whole,
 * since the page's policy could be the one that is lost otherwise.
 */
private fun Map.Entry<String, String>.canBeSent(): Boolean =
    HEADER_NAME.matches(key) && value.all { it in ' '..'~' }
