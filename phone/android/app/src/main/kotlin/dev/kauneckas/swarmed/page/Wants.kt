package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Press

/** What a page can ask of its host. There is nothing else, whatever path it names. */
internal sealed interface Wants {
    data object Listing : Wants

    /** A command, which is a press if it has a name. */
    class Call(
        val command: String,
        val press: Press?,
    ) : Wants

    data object Events : Wants

    /** What came of a press. It names one and is none: this is a question. */
    class CameOf(
        val press: Press,
    ) : Wants
}

/** The press that this is, whose name says how to find out what came of it. */
internal val Wants.press: Press? get() = (this as? Wants.Call)?.press

/**
 * What the page wants, or null if that is nothing it can have. A press that is named only by half, or
 * with a name that no host takes, is not made one without a name: the page counts on asking after it.
 */
internal fun PageSays.Ask.wants(): Wants? {
    val press = press()
    val named = PRESS_HEADER in headers || RUN_HEADER in headers
    return when {
        named && press == null -> null
        path.startsWith(CALLS) -> call(press)
        pieces > 0 -> null
        else -> question(press)
    }
}

private fun PageSays.Ask.press(): Press? {
    val key = headers[PRESS_HEADER]?.takeIf { it.length in KEY_LENGTH && it.isOfSigns() }
    val run = headers[RUN_HEADER]?.takeIf { it.length in RUN_LENGTH && it.isOfSigns() }
    return if (key == null || run == null) null else Press(key, run)
}

private fun PageSays.Ask.call(press: Press?): Wants? {
    val command = path.removePrefix(CALLS)
    return if (method == "POST" && COMMAND.matches(command)) Wants.Call(command, press) else null
}

private fun PageSays.Ask.question(press: Press?): Wants? =
    when ("$method $path") {
        "GET /api" -> Wants.Listing
        "GET /api/events" -> Wants.Events
        "POST /api/press" -> press?.let(Wants::CameOf)
        else -> null
    }

private fun String.isOfSigns() = all { it in '!'..'~' }

private const val CALLS = "/api/call/"

/** As the host's commands are written, so that nothing else ends up in a path. */
private val COMMAND = Regex("[a-z0-9_]{1,100}")
private const val PRESS_HEADER = "swarmed-press"
private const val RUN_HEADER = "swarmed-run"

/** The host's own rule, `Press::key_fits` in `crates/protocol/src/press.rs`. */
private val KEY_LENGTH = 16..64

/** The host makes up the name of its run, of 32 letters (`random_id` in `crates/serve/src/views.rs`). */
private val RUN_LENGTH = 1..128
