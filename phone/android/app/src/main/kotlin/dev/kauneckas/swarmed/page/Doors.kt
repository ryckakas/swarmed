package dev.kauneckas.swarmed.page

/**
 * The origin of the host's own page, as `crates/protocol/src/address.rs` has it. The reasons for both
 * addresses are there.
 */
internal const val PAGE_ADDRESS = "https://app.swarmed.invalid"

/** The origin of agents' views and MCP apps, as `crates/protocol/src/address.rs` has it. */
internal const val VIEWS_ADDRESS = "https://views.swarmed.invalid"

/** What the path of a shared image begins with. No file of a host's page is ever looked for there. */
internal const val SHARED = "/share/"

/** Where a request of the page's, or of anything in it, leads. */
internal sealed interface Door {
    /** To the page's own files. Which one [path] names, if any, is for [OpenPage.file] to say. */
    class File(
        val path: String,
    ) : Door

    /** To an image that another app shared, for the page alone, by a [word] that it was given. */
    class Shared(
        val word: String,
    ) : Door

    /** To what the page has in its frames. Which document [path] names, if any, only its host knows. */
    class View(
        val path: String,
    ) : Door

    /** Nowhere, though it is one of the app's two addresses: the app answers that it gives nothing. */
    class Shut(
        val isViews: Boolean,
    ) : Door

    /**
     * Out of the phone. **The app answers that it gives nothing** here too, unless an MCP app in the
     * page declared the origin of this address and has a [WayOut].
     */
    data object Out : Door
}

/**
 * The door for a request to [address], which WebView has brought into the form that every browser
 * gives an address: small letters, no port that goes without saying, no `..`.
 *
 * **It is compared letter by letter, and nothing is put right first.** What is written in another way
 * is another address, and shut: so nothing hangs on whether two programs read a strange one alike.
 */
internal fun doorFor(
    address: String,
    method: String,
): Door {
    val file = address.pathAt(PAGE_ADDRESS)
    val view = address.pathAt(VIEWS_ADDRESS)
    return when {
        file == null && view == null -> Door.Out
        method != "GET" -> Door.Shut(isViews = view != null)
        file?.startsWith(SHARED) == true -> Door.Shared(file.removePrefix(SHARED))
        file != null -> Door.File(file)
        else -> Door.View(view.orEmpty())
    }
}

/**
 * The path that this address has at [origin], as it is written there, or null if it is of another
 * one. What follows a `?` or a `#` names no file, and is left out as the host does it.
 */
private fun String.pathAt(origin: String): String? =
    if (startsWith("$origin/")) drop(origin.length).takeWhile { it != '?' && it != '#' } else null
