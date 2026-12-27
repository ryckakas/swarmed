package dev.kauneckas.swarmed.page

/** Why the phone's WebView cannot show a host's page. */
sealed interface Misfit {
    /** The phone has none, or its user turned it off. */
    data object None : Misfit

    /** What it has for a version does not look like one of WebView's, so nobody knows how old it is. */
    data object Unreadable : Misfit

    /**
     * It is too old by the first number of its version, which is [version]. A maker's own count that
     * looks like WebView's is taken for one, since nothing tells the two apart.
     */
    data class Old(
        val version: Int,
    ) : Misfit

    /** It is new enough by its [version], and still does not have all that the app needs of it. */
    data class Lacks(
        val version: Int,
    ) : Misfit
}

/**
 * What is wrong with the phone's WebView, or null if it can show a host's page. The user updates it
 * as they update an app, so the answer can be another one at the next start.
 *
 * [version] is the name that its version has, such as `149.0.7827.0`, or null if the phone has no
 * WebView. [lowest] is `R.integer.lowest_webview`, which says why it is that one. [hasAll] is whether
 * it has all that the app needs of it beside its version.
 */
internal fun misfitOf(
    version: String?,
    lowest: Int,
    hasAll: Boolean,
): Misfit? {
    if (version == null) return Misfit.None
    val number = VERSION.matchEntire(version)?.run { groupValues[1].toInt() }
    return when {
        number == null -> Misfit.Unreadable
        number < lowest -> Misfit.Old(number)
        !hasAll -> Misfit.Lacks(number)
        else -> null
    }
}

/**
 * Four numbers, of which the first counts up with each version. Who builds a WebView of their own may
 * add one at the end.
 */
private val VERSION = Regex("""([0-9]{1,9})(\.[0-9]+){3,4}""")
