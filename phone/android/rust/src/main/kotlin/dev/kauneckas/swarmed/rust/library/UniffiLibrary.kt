package dev.kauneckas.swarmed.rust.library

import android.content.Context
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.RustLibrary
import dev.kauneckas.swarmed.rust.generated.Engine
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
            Loaded.Ready(orThrow("load") { UniffiRust(version(), Engine.start(), names) })
        } catch (error: LinkageError) {
            Loaded.Failed(error)
        } catch (error: StartException) {
            Loaded.Failed(error)
        } catch (error: IllegalStateException) {
            Loaded.Failed(error)
        }
}
