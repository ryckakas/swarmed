package dev.kauneckas.swarmed.rust.library

import android.util.Log
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.InternalException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch

/**
 * Does [work], or has [broke] say that it broke, with the name of the [call] as the place.
 *
 * Rust catches its own bugs and tells where they were. What still comes as an [InternalException] is
 * a bug at the border, and its text may hold an address. So the exception ends here: nobody shows,
 * logs or passes on any of it.
 */
internal inline fun <T> orBroke(
    call: String,
    broke: (Broke) -> T,
    work: () -> T,
): T =
    try {
        work()
    } catch (_: InternalException) {
        broke(Broke(call))
    }

/** The same for what goes on telling: that it broke is the last it tells. */
internal fun <T> Flow<T>.orBroke(
    call: String,
    broke: (Broke) -> T,
): Flow<T> =
    catch { error ->
        if (error !is InternalException) throw error
        emit(broke(Broke(call)))
    }

/** For a call that gives what the app cannot go on without, and has no case for having broken. */
internal inline fun <T> orThrow(
    call: String,
    work: () -> T,
): T = orBroke(call, { error("Rust broke at ${it.place}") }, work)

/**
 * For a call that gives nothing: the app goes on as if it had been done. Where it broke stands in
 * the app's log, on one line, and nothing else does.
 */
internal inline fun orLog(
    call: String,
    work: () -> Unit,
) {
    val broke: Broke? =
        orBroke(call, { it }) {
            try {
                work()
                null
            } catch (error: Broken) {
                error.told()
            }
        }
    if (broke != null) Log.e("Swarmed", "Rust broke at ${broke.place}")
}
