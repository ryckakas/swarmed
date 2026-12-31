package dev.kauneckas.swarmed.page

/**
 * One origin that an MCP app may reach, as its server declared it: a [host], or `*.` and a host for all
 * names below that one, at one [port]. It is reached by `https:` and by `wss:`.
 */
internal data class Reach(
    val host: String,
    val port: Int,
) {
    /** As an entry of the list that WebView goes by. */
    val listed: String get() = if (port == HTTPS) "\"$SCHEME$host\"" else "\"$SCHEME$host:$port\""

    /**
     * As a rule of the proxy's. It names no scheme, or a web socket would stay shut, and always the
     * port, or every port of the host would be open.
     */
    val rule: String get() = "$host:$port"

    /** Whether [address] is of this origin, in the form that WebView gives every address. */
    fun has(address: String): Boolean {
        val rest = address.removePrefix(SCHEME).takeIf { it != address } ?: return false
        // Letter by letter, as every door: one with a user in it is no address of this origin.
        val authority = rest.takeWhile { it !in "/?#" }
        val name = authority.removeSuffix(":$port").takeIf { it != authority || port == HTTPS }
        return when {
            name == null -> false
            host.startsWith(ALL_BELOW) -> name.isBelow(host.removePrefix(ALL_BELOW))
            else -> name == host
        }
    }

    private fun String.isBelow(name: String): Boolean =
        endsWith(".$name") && isName(removeSuffix(".$name"), least = 1)
}

/**
 * The origins that a host's [list] of what an MCP app may connect to names, in the one form in which
 * hosts write it (`crates/core/src/views/policy.rs`). **Whatever else is in it, there is none.**
 *
 * It takes no host at its word that it left out what no app may have. So it refuses by itself all that
 * `origin_of` in `crates/core/src/apps.rs` refuses: an IP address, a name without a dot, all below
 * `localhost` and `invalid`, any scheme but `https:`. One table of cases holds both to that,
 * `crates/protocol/cases/origins.json`.
 *
 * What a name leads to is not looked up here. A public one can lead to a machine on the network that
 * the phone is in.
 */
internal fun reachesOf(list: String?): Set<Reach> {
    val inner = list?.takeIf { it.length <= LONGEST_LIST }?.within("(", ")")
    if (inner.isNullOrEmpty()) return emptySet()
    val each = inner.split(' ')
    val read = if (each.size <= MOST) each.mapNotNull { it.within("\"", "\"")?.reach() } else null
    return read?.takeIf { it.size == each.size }.orEmpty().toSet()
}

/** The list for WebView of [reaches], which without any lets nothing through. It is never empty. */
internal fun listOfReaches(reaches: Set<Reach>): String =
    reaches.joinToString(separator = " ", prefix = "(", postfix = ")") { it.listed }

private fun String.reach(): Reach? {
    val authority = removePrefix(SCHEME).takeIf { it != this } ?: return null
    val host = authority.substringBefore(':')
    val port = if (host == authority) HTTPS else portOf(authority.drop(host.length + 1))
    val isHost = host.length <= LONGEST_HOST && isName(host.removePrefix(ALL_BELOW), least = 2)
    return if (port != null && isHost && host.hasDomain()) Reach(host, port) else null
}

/** As it is written everywhere: with no sign and no 0 before it. */
private fun portOf(text: String): Int? =
    text.toIntOrNull()?.takeIf { it in 1..HIGHEST_PORT && it.toString() == text }

/** Whether [text] is at [least] so many labels with dots between them, in small letters. */
private fun isName(
    text: String,
    least: Int,
): Boolean = text.split('.').let { all -> all.size >= least && all.all(LABEL::matches) }

/**
 * Whether this name ends in what can be a top-level domain. Each of those begins with a letter, so what
 * ends in a part that begins with a digit is an IP address, also one that is written with `0x`. All
 * names below `localhost` are this device. And no server has one below `invalid`, where [PAGE_ADDRESS]
 * and [VIEWS_ADDRESS] are: a frame that could reach those would get the page's files.
 */
private fun String.hasDomain(): Boolean =
    substringAfterLast('.').let { it.first() in 'a'..'z' && it != "localhost" && it != "invalid" }

/** What stands between [start] and [end], or null if this does not begin and end so. */
private fun String.within(
    start: String,
    end: String,
): String? =
    if (length >= start.length + end.length && startsWith(start) && endsWith(end)) {
        substring(start.length, length - end.length)
    } else {
        null
    }

private const val SCHEME = "https://"
private const val ALL_BELOW = "*."
private const val HTTPS = 443
private const val HIGHEST_PORT = 65_535
private val LABEL = Regex("[a-z0-9]([a-z0-9-]*[a-z0-9])?")

/** As many letters as a name in DNS has at most (`MAX_HOST_CHARS` there). A `*.` counts too. */
private const val LONGEST_HOST = 253

/** How many origins one app may reach: `most` in the table of cases. */
private const val MOST = 96

/** What [MOST] of the longest have, each with quotes, a scheme, a port and the space after it. */
private const val LONGEST_LIST = MOST * (LONGEST_HOST + 20)
