package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Paired
import dev.kauneckas.swarmed.rust.Pairing
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.Unpaired
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.PairException
import dev.kauneckas.swarmed.rust.generated.Pair as RustPair
import dev.kauneckas.swarmed.rust.generated.Pairing as RustPairing
import dev.kauneckas.swarmed.rust.generated.Phone as RustPhone
import dev.kauneckas.swarmed.rust.generated.Unpaired as RustUnpaired

/**
 * What Rust gives is used on the coroutine it came to, never through a `withContext`: that one drops
 * what it has when it is cancelled, and a pairing dropped so would go on until it is collected.
 */
internal class UniffiPhone(
    private val phone: RustPhone,
) : Phone {
    override suspend fun pair(
        code: Code,
        name: String,
    ): Pair =
        orBroke("Phone.pair", { it }) {
            try {
                phone.pair((code as UniffiCode).code, name).told()
            } catch (error: PairException) {
                error.told()
            }
        }

    override fun keep(
        host: Host,
        atRest: Boolean,
    ): Kept =
        orThrow("Phone.keep") {
            val known = (host as UniffiHost).host
            UniffiKept(if (atRest) phone.keepAtRest(known) else phone.keep(known))
        }

    override suspend fun unpair(host: Host): Unpaired =
        orBroke("Phone.unpair", { it }) {
            try {
                phone.unpair((host as UniffiHost).host).told()
            } catch (error: Broken) {
                error.told()
            }
        }

    override suspend fun close() = orLog("Phone.close") { phone.shut() }
}

private fun RustPair.told(): Pair =
    when (this) {
        RustPair.Known -> Pair.Known
        is RustPair.Asked -> Pair.Asked(UniffiPairing(pairing))
    }

internal fun RustUnpaired.told(): Unpaired =
    when (this) {
        RustUnpaired.OFF_THE_LIST -> Unpaired.OffTheList
        RustUnpaired.NOT_CONFIRMED -> Unpaired.NotConfirmed
    }

/** Reads what there is to show as it is made, so that nothing can break later. */
private class UniffiPairing(
    private val pairing: RustPairing,
) : Pairing {
    override val number = pairing.number()
    override val hostName = pairing.hostName()

    override suspend fun answered(): Paired =
        orBroke("Pairing.answered", { it }) {
            try {
                pairing.answered()
                Paired.Yes
            } catch (error: PairException) {
                error.told()
            }
        }

    override fun tryNow() = orLog("Pairing.tryNow") { pairing.tryNow() }

    override fun end() = orLog("Pairing.end") { pairing.end() }
}

internal fun PairException.told(): PairFailed =
    when (this) {
        is PairException.Used -> PairFailed.Used
        is PairException.Expired -> PairFailed.Expired
        is PairException.Unanswered -> PairFailed.Unanswered
        is PairException.Refused -> PairFailed.Refused
        is PairException.Ended -> PairFailed.Ended
        is PairException.NotKnown -> PairFailed.NotKnown
        is PairException.VersionsDoNotFit -> PairFailed.VersionsDoNotFit(older.told(), hostVersion)
        is PairException.NotReached -> PairFailed.NotReached(how.told())
        is PairException.TryAgain -> PairFailed.TryAgain
        is PairException.Stopped -> PairFailed.Stopped
        is PairException.Broke -> Broke(place)
    }
