package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.WaitingKind
import dev.kauneckas.swarmed.rust.generated.PushException
import dev.kauneckas.swarmed.rust.generated.PushRegistration as RustPushRegistration
import dev.kauneckas.swarmed.rust.generated.PushStanding as RustPushStanding
import dev.kauneckas.swarmed.rust.generated.PushTried as RustPushTried
import dev.kauneckas.swarmed.rust.generated.Pushed as RustPushed
import dev.kauneckas.swarmed.rust.generated.Waiting as RustWaiting
import dev.kauneckas.swarmed.rust.generated.WaitingKind as RustWaitingKind

internal fun PushRegistration.asked() =
    RustPushRegistration(address, signer, key, secret, off.map { it.asked() })

internal fun RustPushStanding.told() = PushStood.Stands(on, key, registered)

internal fun RustPushTried.told(): PushTried =
    when (this) {
        RustPushTried.SENT -> PushTried.Sent
        RustPushTried.GONE -> PushTried.Gone
        RustPushTried.NOT_REACHED -> PushTried.NotReached
        RustPushTried.UNKNOWN -> PushTried.Unknown
    }

/**
 * A key or a secret that is none is told as broken off at the border, since that is what it is: a bug
 * on this side of it. No word of the host's would be true, which was asked nothing.
 */
internal fun PushException.told(): PushFailed =
    when (this) {
        is PushException.TooOld -> PushFailed.TooOld
        is PushException.Unreadable -> PushFailed.Asked(Broke("Pushes.pushRegister"))
        is PushException.Asked -> PushFailed.Asked(why.told())
    }

internal fun RustPushed.told(): Pushed =
    when (this) {
        is RustPushed.Waits -> Pushed.Waits(number, waits.map { it.told() }, more)
        is RustPushed.Sample -> Pushed.Sample
        is RustPushed.SomethingWaits -> Pushed.SomethingWaits
        is RustPushed.Unknown -> Pushed.Unknown
    }

private fun RustWaiting.told() =
    Waiting(
        wait = Wait(session, kind.told(), since),
        title = title,
        repository = repository,
        task = task,
        quiet = quiet,
    )

internal fun RustWaitingKind.told(): WaitingKind =
    when (this) {
        RustWaitingKind.NEEDS_YOU -> WaitingKind.NeedsYou
        RustWaitingKind.FAILED -> WaitingKind.Failed
        RustWaitingKind.FINISHED -> WaitingKind.Finished
    }

internal fun WaitingKind.asked(): RustWaitingKind =
    when (this) {
        WaitingKind.NeedsYou -> RustWaitingKind.NEEDS_YOU
        WaitingKind.Failed -> RustWaitingKind.FAILED
        WaitingKind.Finished -> RustWaitingKind.FINISHED
    }
