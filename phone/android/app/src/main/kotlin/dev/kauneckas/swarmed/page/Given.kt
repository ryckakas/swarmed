package dev.kauneckas.swarmed.page

import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream

/**
 * What the app gives a page that asks for [file], which is the host's own answer.
 *
 * WebView makes the header for the kind of file from the two fields that it has for that, so it is
 * taken out of the others.
 */
internal fun given(file: PageFile): WebResourceResponse {
    val headers = file.headers.filterKeys { !it.equals(TYPE, ignoreCase = true) }
    val type = file.type.orEmpty()
    return WebResourceResponse(
        type.substringBefore(';').trim().ifEmpty { "application/octet-stream" },
        CHARSET.find(type)?.groupValues?.get(1),
        file.status,
        if (file.status == OK) "OK" else "Other",
        withOwn(headers),
        file.body,
    )
}

/**
 * The answer to whatever is not of the page's own files: that the app gives nothing. In a frame this
 * too is a document of the page's own address.
 */
internal fun refused(): WebResourceResponse =
    WebResourceResponse(
        "text/plain",
        "utf-8",
        FORBIDDEN,
        "Forbidden",
        withOwn(emptyMap()),
        ByteArrayInputStream(ByteArray(0)),
    )

/**
 * The [headers] of an answer, the host's, and the app's own beside them. **Every answer has these,**
 * and not the page alone, since a frame and a worker go by their own.
 *
 * - **The app's policy stands beside the host's,** parted by a comma, and WebView goes by both: it can
 *   only make it stricter.
 * - **The list of what the page may connect to is the app's alone.** WebView shows nothing of a page
 *   whose list it cannot read, so that has to be tried on a device after every change.
 */
private fun withOwn(headers: Map<String, String>): Map<String, String> {
    val hosts = headers.filterKeys { !it.equals(LIST_HEADER, ignoreCase = true) }
    val name = hosts.keys.find { it.equals(POLICY_HEADER, ignoreCase = true) } ?: POLICY_HEADER
    val policy = listOfNotNull(hosts[name], OWN_POLICY).joinToString(", ")
    return hosts + mapOf(name to policy, LIST_HEADER to OWN_LIST)
}

/** The page speaks to nobody but the app, whatever the host's policy leaves open. */
internal const val OWN_POLICY = "connect-src 'self'"

/**
 * What the page may connect to: its own address, and the one that #867 loads from. So it reaches no
 * other, whatever way a script tries. WebView goes by it from `R.integer.lowest_webview` on.
 */
internal const val OWN_LIST = """(response-origin "$VIEWS_ADDRESS/*")"""

private const val POLICY_HEADER = "Content-Security-Policy"
private const val LIST_HEADER = "Connection-Allowlist"
private const val TYPE = "Content-Type"
private const val OK = 200
private const val FORBIDDEN = 403
private val CHARSET = Regex("""charset="?([A-Za-z0-9_-]+)""", RegexOption.IGNORE_CASE)
