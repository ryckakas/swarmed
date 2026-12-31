package dev.kauneckas.swarmed.page

import android.webkit.WebResourceResponse
import dev.kauneckas.swarmed.share.Drawn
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
 * What the app gives a frame that asks for this [document], an agent's view or an MCP app. Nothing of
 * the page's own is in it, neither its policy nor its list, and of the host's headers two alone:
 *
 * - **The host's policy,** and the app's own beside it, as for the page's files. So the document has an
 *   origin of its own, without the page's storage or its files, and no other page has it in a frame,
 *   whatever the host says.
 * - **The host's list of what it may connect to,** written anew from what the app has read in it. So
 *   what WebView goes by and what the app opens are the same. Where the host sends none, or one that
 *   the app cannot read, it is the one that lets nothing through.
 */
internal fun given(document: Document): WebResourceResponse =
    WebResourceResponse(
        "text/html",
        "utf-8",
        OK,
        "OK",
        ofView(document.policy, document.reaches),
        document.body,
    )

/**
 * What the app gives the page that asks for an image which another app shared. One that cannot be read has a
 * status of its own: the page puts the rest where the user wants it, and says how many are missing. Where
 * the app gives nothing at all ([refused]) it puts nothing there.
 */
internal fun given(image: Drawn): WebResourceResponse {
    val jpeg = (image as? Drawn.Anew)?.jpeg
    return WebResourceResponse(
        if (jpeg == null) "text/plain" else "image/jpeg",
        null,
        if (jpeg == null) UNREAD else OK,
        if (jpeg == null) "Unread" else "OK",
        withOwn(OF_AN_IMAGE),
        ByteArrayInputStream(jpeg ?: ByteArray(0)),
    )
}

/** Nothing keeps it, and nothing but the page's own address can have it in what it shows. */
private val OF_AN_IMAGE =
    mapOf(
        "Cache-Control" to "no-store",
        "X-Content-Type-Options" to "nosniff",
        "Cross-Origin-Resource-Policy" to "same-origin",
    )

/**
 * The answer to whatever the app does not give, which has nothing in it. In a frame this too is a
 * document, of the page's own address or of the views' ([isView]), and goes by the headers there.
 */
internal fun refused(isView: Boolean = false): WebResourceResponse =
    WebResourceResponse(
        "text/plain",
        "utf-8",
        FORBIDDEN,
        "Forbidden",
        if (isView) ofView(policy = null, reaches = emptySet()) else withOwn(emptyMap()),
        ByteArrayInputStream(ByteArray(0)),
    )

private fun ofView(
    policy: String?,
    reaches: Set<Reach>,
): Map<String, String> =
    mapOf(
        POLICY_HEADER to listOfNotNull(policy, VIEW_POLICY).joinToString(", "),
        LIST_HEADER to listOfReaches(reaches),
        "Cache-Control" to "no-store",
        "X-Content-Type-Options" to "nosniff",
        "Referrer-Policy" to "no-referrer",
    )

/**
 * The [headers] of an answer from the page's own address, the host's, and the app's own beside them.
 * **Every answer has these,** and not the page alone, since a frame and a worker go by their own.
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

/**
 * What a frame of the page may show: an agent's view or an MCP app, and no more. Each of them can take
 * its frame elsewhere, and only the page's policy says to where. At one of the page's files it would be
 * without [VIEW_POLICY], and at an origin that an app declared without anything of the app's.
 */
internal const val OWN_FRAMES = "frame-src $VIEWS_ADDRESS"

/** The page speaks to nobody but the app, whatever the host's policy leaves open. */
internal const val OWN_POLICY = "connect-src 'self'; $OWN_FRAMES"

/** An origin of its own, and a frame of the page's alone, as the host has it for each document too. */
internal const val VIEW_POLICY = "sandbox allow-scripts; frame-ancestors $PAGE_ADDRESS"

/**
 * What the page may connect to: its own address, and the one that its frames load from. So it reaches
 * no other, whatever way a script tries. WebView goes by it from `R.integer.lowest_webview` on.
 */
internal const val OWN_LIST = """(response-origin "$VIEWS_ADDRESS/*")"""

internal const val POLICY_HEADER = "Content-Security-Policy"
internal const val LIST_HEADER = "Connection-Allowlist"
private const val TYPE = "Content-Type"
private const val OK = 200
private const val FORBIDDEN = 403

/** As `ui/src/api/bridge.ts` knows it. */
internal const val UNREAD = 422
private val CHARSET = Regex("""charset="?([A-Za-z0-9_-]+)""", RegexOption.IGNORE_CASE)
