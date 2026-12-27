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
    val type: String? = headers.entries.find { it.key.equals("Content-Type", true) }?.value

    override fun toString(): String = "PageFile($status)"
}
