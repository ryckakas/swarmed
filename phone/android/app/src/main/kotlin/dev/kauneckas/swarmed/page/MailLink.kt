package dev.kauneckas.swarmed.page

import android.net.Uri

/** What the address of every new mail begins with. */
internal const val MAIL = "mailto:"

/**
 * The address of a new mail, made anew of what [written] says: whom it goes to, `cc`, the subject
 * and the text. Null if that says nothing, or nothing that can be trusted.
 *
 * [written] may come from an agent's text, and the user sends what their mail app shows them. So
 * everything else in it is left out, since a mail app may do it without showing it: `bcc`, a file to
 * attach, any other header.
 *
 * - **A field counts by its name as a mail app reads it,** in small letters and with nothing encoded.
 * - **A field that is there twice:** every address in it counts, but only the first subject and the
 *   first text, since each mail app would pick another.
 * - **A subject is one line,** since a line break in it could begin another header.
 * - **A text that a mail app could take for another field makes the link useless:** see [hides].
 */
internal fun mailOf(written: String): String? {
    val said = written.removePrefix(MAIL).substringBefore('#')
    val fields = fieldsIn(said.substringAfter('?', ""))
    val to = addressesIn(listOf(Uri.decode(said.substringBefore('?'))) + fields[TO].orEmpty())
    val cc = addressesIn(fields[CC].orEmpty())
    val subject = oneLine(fields[SUBJECT]?.first().orEmpty())
    val body = plainText(fields[BODY]?.first().orEmpty())
    val good = to != null && cc != null && !hides(subject) && !hides(body)
    return if (good) {
        joined(to, mapOf(CC to cc, SUBJECT to Uri.encode(subject), BODY to Uri.encode(body)))
    } else {
        null
    }
}

private fun joined(
    to: String,
    fields: Map<String, String>,
): String? {
    val said = fields.filterValues(String::isNotEmpty)
    val query = said.entries.joinToString("&") { (name, value) -> "$name=$value" }
    return when {
        query.isNotEmpty() -> "$MAIL$to?$query"
        to.isNotEmpty() -> MAIL + to
        else -> null
    }
}

/** The fields that a mail gets, each with all that [query] says for it, nothing of it encoded. */
private fun fieldsIn(query: String): Map<String, List<String>> =
    query
        .split('&')
        .map { fieldName(it) to Uri.decode(it.substringAfter('=', "")) }
        .filter { (name, _) -> name in setOf(TO, CC, SUBJECT, BODY) }
        .groupBy({ (name, _) -> name }, { (_, value) -> value })

private fun fieldName(field: String): String = Uri.decode(field.substringBefore('=')).lowercase()

/**
 * Whether a mail app could find a field in [text] that it does not show. Android's own reader,
 * `android.net.MailTo`, first undoes the encoding and then looks for the fields: to a mail app that
 * uses it, `&bcc=` in a subject is no part of the subject.
 */
private fun hides(text: String): Boolean {
    val names = text.split('&').drop(1).map(::fieldName)
    return names.any { name -> UNSHOWN.any { it in name } }
}

/**
 * All addresses in [lists], as a new link has them. Null if one of them is none: leaving out that one
 * alone would send a mail to fewer than the link says, and nobody would be told.
 */
private fun addressesIn(lists: List<String>): String? {
    val each = lists.flatMap { list -> list.split(',').map { it.trim(' ') } }.filter { it != "" }
    return if (each.all(::isAddress)) each.joinToString(",") { Uri.encode(it, "@") } else null
}

private fun isAddress(said: String): Boolean =
    said.length <= LONGEST_ADDRESS && ADDRESS.matches(said)

private fun oneLine(said: String): String =
    said.map { if (it.isISOControl()) ' ' else it }.joinToString("").trim()

/** Line breaks as a mail has them, and no other sign that is none to see. */
private fun plainText(said: String): String =
    said
        .replace("\r\n", "\n")
        .replace('\r', '\n')
        .filter { it == '\n' || it == '\t' || !it.isISOControl() }
        .replace("\n", "\r\n")

private const val TO = "to"
private const val CC = "cc"
private const val SUBJECT = "subject"
private const val BODY = "body"

/** What is in the names of the fields that matter most: `attach` and `attachment` are both in use. */
private val UNSHOWN = listOf("bcc", "attach")

/** What SMTP has room for. */
private const val LONGEST_ADDRESS = 254

/**
 * As a browser tells one in a form, by HTML's rule: no name beside it, no quotes, no brackets. It
 * leaves out the four signs of that rule that mean something in a link: `&`, `?`, `#` and `%`.
 */
private val ADDRESS = Regex("""[A-Za-z0-9.!$'*+/=^_`{|}~-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*""")
