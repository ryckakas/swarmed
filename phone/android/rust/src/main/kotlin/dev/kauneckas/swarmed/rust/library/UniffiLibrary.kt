package dev.kauneckas.swarmed.rust.library

import android.content.Context
import android.util.Log
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.RustLibrary
import dev.kauneckas.swarmed.rust.generated.Engine
import dev.kauneckas.swarmed.rust.generated.Family
import dev.kauneckas.swarmed.rust.generated.Lookup
import dev.kauneckas.swarmed.rust.generated.StartException
import dev.kauneckas.swarmed.rust.generated.uniffiEnsureInitialized
import dev.kauneckas.swarmed.rust.generated.version

/** The library built from crates/phone-ffi, which META-INF/services names to the app. */
class UniffiLibrary : RustLibrary {
    override fun load(context: Context): Loaded =
        try {
            // Loads it, and compares it with the Kotlin code that was written for it.
            uniffiEnsureInitialized()
            val names = AndroidLookup(asksAndroid(context))
            Loaded.Ready(orThrow("load") { UniffiRust(version(), engine(), names) })
        } catch (error: LinkageError) {
            Loaded.Failed(error)
        } catch (error: StartException) {
            Loaded.Failed(error.told())
        } catch (error: IllegalStateException) {
            Loaded.Failed(error)
        }
}

/**
 * What everything in Rust runs on, after a first answer to it has crossed alone. Two that meet can
 * end the app: `lookup.rs` in crates/phone-ffi says why.
 */
private fun engine(): Engine =
    Engine.start().also { engine ->
        orLog("Engine.firstAnswer") {
            val answered = engine.firstAnswer(FindsNothing)
            if (!answered) Log.w("Swarmed", "Kotlin did not answer Rust in time while loading")
        }
    }

/** Answers at once, and asks nobody. */
private object FindsNothing : Lookup {
    override suspend fun addresses(
        name: String,
        family: Family,
    ): List<ByteArray> = emptyList()
}

/**
 * Why Rust cannot run, for the app's log. Written out case by case, so that nothing gets there
 * unseen that is added in Rust.
 */
internal fun StartException.told() =
    IllegalStateException(
        when (this) {
            is StartException.Refused -> "Rust did not start: $why"
            is StartException.Broke -> "Rust broke at $place"
        },
    )
