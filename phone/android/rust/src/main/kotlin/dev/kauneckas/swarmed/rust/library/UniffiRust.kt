package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.generated.BadCode
import dev.kauneckas.swarmed.rust.generated.BadHost
import dev.kauneckas.swarmed.rust.generated.BadKey
import dev.kauneckas.swarmed.rust.generated.Engine
import dev.kauneckas.swarmed.rust.generated.Lookup
import dev.kauneckas.swarmed.rust.generated.readPush
import dev.kauneckas.swarmed.rust.generated.Code as RustCode
import dev.kauneckas.swarmed.rust.generated.Host as RustHost
import dev.kauneckas.swarmed.rust.generated.PhoneKey as RustKey
import dev.kauneckas.swarmed.rust.generated.fit as rustFit

/**
 * The Rust side through UniFFI, whose types and exceptions end in this module.
 *
 * What Rust says is turned into the app's own types by the functions called `told`. Each has a `when`
 * that names every case and no `else`: so a case that is added in Rust does not compile here before
 * somebody has decided what it means to the app.
 */
internal class UniffiRust(
    override val version: String,
    private val engine: Engine,
    private val names: Lookup,
) : Rust {
    override fun fit(speaks: List<UInt>): Fit =
        orBroke("Rust.fit", { it }) { rustFit(speaks).told() }

    override fun newKey(): KeyRead = keyRead("Rust.newKey") { RustKey.generate() }

    override fun key(bytes: ByteArray): KeyRead = keyRead("Rust.key") { RustKey.fromBytes(bytes) }

    private inline fun keyRead(
        call: String,
        key: () -> RustKey,
    ): KeyRead =
        orBroke(call, { it }) {
            try {
                KeyRead.Key(UniffiKey(key()))
            } catch (error: BadKey) {
                error.told()
            }
        }

    override fun code(text: String): CodeRead =
        orBroke("Rust.code", { it }) {
            try {
                CodeRead.Read(UniffiCode(RustCode.read(text)))
            } catch (error: BadCode) {
                error.told()
            }
        }

    override fun pushed(decrypted: ByteArray): Pushed = pushSays { readPush(decrypted) }

    override fun host(
        id: ByteArray,
        relays: List<String>,
    ): HostRead =
        orBroke("Rust.host", { it }) {
            try {
                HostRead.Found(UniffiHost(RustHost.at(id, relays)))
            } catch (error: BadHost) {
                error.told()
            }
        }

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone =
        orThrow("Rust.phone") {
            UniffiPhone(engine.phone((key as UniffiKey).key, appVersion, names))
        }
}
