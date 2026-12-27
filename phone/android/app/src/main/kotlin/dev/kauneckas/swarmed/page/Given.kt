package dev.kauneckas.swarmed.page

import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream

/**
 * What the app gives a page that asks for [file], which is the host's own answer. [isRoot] is whether
 * it is the page itself.
 *
 * WebView makes the header for the kind of file from the two fields that it has for that, so it is
 * taken out of the others.
 */
internal fun given(
    file: PageFile,
    isRoot: Boolean,
): WebResourceResponse {
    val headers = file.headers.filterKeys { !it.equals(TYPE, ignoreCase = true) }
    val type = file.type.orEmpty()
    return WebResourceResponse(
        type.substringBefore(';').trim().ifEmpty { "application/octet-stream" },
        CHARSET.find(type)?.groupValues?.get(1),
        file.status,
        if (file.status == OK) "OK" else "Other",
        if (isRoot) ofRootPage(headers) else headers,
        file.body,
    )
}

/** The answer to whatever is not of the page's own files: that the app gives nothing. */
internal fun refused(): WebResourceResponse =
    WebResourceResponse(
        "text/plain",
        "utf-8",
        FORBIDDEN,
        "Forbidden",
        emptyMap(),
        ByteArrayInputStream(ByteArray(0)),
    )

/**
 * The headers of the page itself: the host's, and here the app adds its own. The app's policy stands
 * beside the host's, parted by a comma, and WebView goes by both: it can only make it stricter.
 */
private fun ofRootPage(headers: Map<String, String>): Map<String, String> {
    val name = headers.keys.find { it.equals(POLICY_HEADER, ignoreCase = true) } ?: POLICY_HEADER
    return headers + (name to listOfNotNull(headers[name], OWN_POLICY).joinToString(", "))
}

/** The page speaks to nobody but the app, whatever the host's policy leaves open. */
internal const val OWN_POLICY = "connect-src 'self'"

private const val POLICY_HEADER = "Content-Security-Policy"
private const val TYPE = "Content-Type"
private const val OK = 200
private const val FORBIDDEN = 403
private val CHARSET = Regex("""charset="?([A-Za-z0-9_-]+)""", RegexOption.IGNORE_CASE)
