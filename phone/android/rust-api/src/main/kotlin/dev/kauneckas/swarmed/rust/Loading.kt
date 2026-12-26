package dev.kauneckas.swarmed.rust

import android.content.Context
import java.util.ServiceConfigurationError
import java.util.ServiceLoader

/** What came of loading the Rust side. */
sealed interface Loaded {
    class Ready(
        val rust: Rust,
    ) : Loaded

    /**
     * The library is missing, is for another processor, or was not built together with its Kotlin
     * code: that stays so until another APK is installed. Or the system gave it no threads, which
     * another start of the app may mend. The app can say that it did not load, and nothing else.
     */
    class Failed(
        val why: Throwable,
    ) : Loaded
}

/**
 * Loads the Rust side. Only the module `:rust` implements it, and [loadRust] finds that by its
 * name in `META-INF/services`: so the app compiles without the library and without Rust.
 */
interface RustLibrary {
    fun load(context: Context): Loaded
}

/**
 * Loads the library and gives what it holds. It reads files, so it is for no thread that draws.
 *
 * The app does this once for each of its processes.
 */
fun loadRust(context: Context): Loaded =
    try {
        val libraries = ServiceLoader.load(RustLibrary::class.java, context.classLoader)
        libraries.first().load(context)
    } catch (error: ServiceConfigurationError) {
        Loaded.Failed(error)
    } catch (error: NoSuchElementException) {
        Loaded.Failed(error)
    }
