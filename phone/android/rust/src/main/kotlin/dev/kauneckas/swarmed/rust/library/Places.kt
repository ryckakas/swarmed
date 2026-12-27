package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.generated.BadCode
import dev.kauneckas.swarmed.rust.generated.BadHost
import dev.kauneckas.swarmed.rust.generated.BadKey
import dev.kauneckas.swarmed.rust.generated.Code as RustCode
import dev.kauneckas.swarmed.rust.generated.Host as RustHost
import dev.kauneckas.swarmed.rust.generated.PhoneKey as RustKey
import dev.kauneckas.swarmed.rust.generated.RelaysTold as RustRelaysTold

internal class UniffiKey(
    val key: RustKey,
) : PhoneKey() {
    override fun bytes(): ByteArray = orThrow("PhoneKey.bytes", key::toBytes)
}

/** Reads all there is as it is made, so that nothing can break later. */
internal class UniffiHost(
    val host: RustHost,
) : Host() {
    override val id = host.id()
    override val relays = host.relays()
}

internal class UniffiCode(
    val code: RustCode,
) : Code() {
    override val host = UniffiHost(code.host())
}

internal fun BadKey.told(): KeyRead =
    when (this) {
        is BadKey.Length -> KeyRead.NotOne
        is BadKey.Broke -> Broke(place)
    }

internal fun BadHost.told(): HostRead =
    when (this) {
        is BadHost.Id -> HostRead.BadId
        is BadHost.Relay -> HostRead.BadRelay
        is BadHost.NoRelay -> HostRead.NoRelay
        is BadHost.Broke -> Broke(place)
    }

internal fun RustRelaysTold.told(): RelaysTold =
    when (this) {
        is RustRelaysTold.Changed -> RelaysTold.Changed(UniffiHost(host))
        is RustRelaysTold.Broke -> Broke(place)
    }

internal fun BadCode.told(): CodeRead =
    when (this) {
        is BadCode.Newer -> CodeRead.Newer
        is BadCode.ForBrowser -> CodeRead.ForBrowser
        is BadCode.NotOne -> CodeRead.NotOne
        is BadCode.Broke -> Broke(place)
    }
