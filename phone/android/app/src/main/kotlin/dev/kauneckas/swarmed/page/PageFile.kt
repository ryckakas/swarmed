package dev.kauneckas.swarmed.page

import java.io.InputStream

/** One file of a host's UI as a page gets it: just as the host sent it. */
class PageFile(
    /** By HTTP's numbers. */
    val status: Int,
    /** All that the host sent, the page's policy among them. */
    val headers: Map<String, String>,
    /** What is in it. Whoever got the file closes this. */
    val body: InputStream,
) {
    /** What kind of file it is, as the host's header says it, such as `text/html; charset=utf-8`. */
    val type: String? = typeIn(headers)

    override fun toString(): String = "PageFile($status)"
}

/** What kind of file it is that a host sends with these [headers]. */
internal fun typeIn(headers: Map<String, String>): String? =
    headers.entries.find { it.key.equals("Content-Type", ignoreCase = true) }?.value
