package dev.kauneckas.swarmed.page

/**
 * Whether the phone's WebView is new enough to show a host's page. The user updates it as they update
 * an app, so the answer can be another one at the next start.
 *
 * [version] is the name that its version has, such as `149.0.7827.0`, or null if the phone has no
 * WebView. One that cannot be read does not fit: some phones' makers count in their own way.
 * [lowest] is `R.integer.lowest_webview`, which says why it is that one. [hasListener] is whether it
 * has all that the app needs of it beside its version.
 */
internal fun webViewFits(
    version: String?,
    lowest: Int,
    hasListener: Boolean,
): Boolean {
    val number = VERSION.matchEntire(version.orEmpty())?.groupValues?.get(1)
    return hasListener && number != null && number.toInt() >= lowest
}

/**
 * Four numbers, of which the first counts up with each version. Who builds a WebView of their own may
 * add one at the end.
 */
private val VERSION = Regex("""([0-9]{1,9})(\.[0-9]+){3,4}""")
