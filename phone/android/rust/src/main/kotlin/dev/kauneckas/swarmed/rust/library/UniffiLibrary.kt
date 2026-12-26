package dev.kauneckas.swarmed.rust.library

import android.content.Context
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.RustLibrary
import dev.kauneckas.swarmed.rust.generated.uniffiEnsureInitialized
import dev.kauneckas.swarmed.rust.generated.version

/** The library built from crates/phone-ffi, which META-INF/services names to the app. */
class UniffiLibrary : RustLibrary {
    override fun load(context: Context): Loaded =
        try {
            // Loads it, and compares it with the Kotlin code that was written for it.
            uniffiEnsureInitialized()
            Loaded.Ready(UniffiRust(version()))
        } catch (error: LinkageError) {
            Loaded.Failed(error)
        }
}

private class UniffiRust(
    override val version: String,
) : Rust {
    override fun newKey(): KeyRead = TODO("does not cross yet")

    override fun key(bytes: ByteArray): KeyRead = TODO("does not cross yet")

    override fun code(text: String): CodeRead = TODO("does not cross yet")

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead = TODO("does not cross yet")

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = TODO("does not cross yet")
}
