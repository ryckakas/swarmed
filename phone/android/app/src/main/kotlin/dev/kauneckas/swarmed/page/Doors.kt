package dev.kauneckas.swarmed.page

/**
 * The origin of the host's own page, as `crates/protocol/src/address.rs` has it. The reasons for both
 * addresses are there.
 */
internal const val PAGE_ADDRESS = "https://app.swarmed.invalid"

/** The origin of agents' views and MCP apps, as `crates/protocol/src/address.rs` has it. */
internal const val VIEWS_ADDRESS = "https://views.swarmed.invalid"

/** Where a request of the page's, or of anything in it, leads. None ever leaves the phone. */
internal sealed interface Door {
    /** To the page's own files. Which one [path] names, if any, is for [OpenPage.file] to say. */
    class File(
        val path: String,
    ) : Door

    /** Nowhere: the app answers that it gives nothing. */
    data object Shut : Door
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
    val file = address.pathAt(PAGE_ADDRESS)?.takeIf { method == "GET" }
    // The one place where a request to VIEWS_ADDRESS is to be answered, once the app shows agents'
    // views (#867).
    return if (file != null) Door.File(file) else Door.Shut
}

/**
 * The path that this address has at [origin], as it is written there, or null if it is of another
 * one. What follows a `?` or a `#` names no file, and is left out as the host does it.
 */
private fun String.pathAt(origin: String): String? =
    if (startsWith("$origin/")) drop(origin.length).takeWhile { it != '?' && it != '#' } else null
