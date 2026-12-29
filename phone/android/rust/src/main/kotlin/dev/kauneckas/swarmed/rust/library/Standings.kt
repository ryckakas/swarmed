package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Fit
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Unreached
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import dev.kauneckas.swarmed.rust.generated.ReachError
import dev.kauneckas.swarmed.rust.generated.Fit as RustFit
import dev.kauneckas.swarmed.rust.generated.Side as RustSide
import dev.kauneckas.swarmed.rust.generated.Standing as RustStanding
import dev.kauneckas.swarmed.rust.generated.Unreached as RustUnreached
import dev.kauneckas.swarmed.rust.generated.Way as RustWay
import dev.kauneckas.swarmed.rust.generated.Welcome as RustWelcome

internal fun RustStanding.told(): Standing =
    when (this) {
        is RustStanding.Reaching -> Standing.Reaching(why?.told())
        is RustStanding.Up -> Standing.Up(welcome.told(), way.told())
        is RustStanding.Over -> Standing.Over(why.told())
        is RustStanding.Stopped -> Standing.Stopped
        is RustStanding.Broke -> Broke(place)
    }

private fun RustWelcome.told() = Welcome(version, speaks, ui)

internal fun RustWay.told(): Way =
    when (this) {
        RustWay.DIRECT -> Way.Direct
        RustWay.RELAY -> Way.Relay
    }

internal fun ReachError.told(): ReachFailed =
    when (this) {
        is ReachError.NotPaired -> {
            ReachFailed.NotPaired
        }

        is ReachError.TryAgain -> {
            ReachFailed.TryAgain
        }

        is ReachError.NotReached -> {
            ReachFailed.NotReached(how.told())
        }

        is ReachError.VersionsDoNotFit -> {
            ReachFailed.VersionsDoNotFit(older.told(), hostVersion, hostSpeaks)
        }
    }

internal fun RustFit.told(): Fit =
    when (this) {
        is RustFit.Fits -> Fit.Fits
        is RustFit.Behind -> Fit.Behind(older.told())
        is RustFit.Apart -> Fit.Apart(older.told())
        is RustFit.Broke -> Broke(place)
    }

internal fun RustSide.told(): Side =
    when (this) {
        RustSide.APP -> Side.App
        RustSide.HOST -> Side.Host
    }

internal fun RustUnreached.told(): Unreached =
    when (this) {
        RustUnreached.PHONE -> Unreached.Phone
        RustUnreached.NO_RELAY -> Unreached.NoRelay
        RustUnreached.RELAY_REFUSES -> Unreached.RelayRefuses
        RustUnreached.NO_ANSWER -> Unreached.NoAnswer
        RustUnreached.REFUSED -> Unreached.Refused
        RustUnreached.SILENT -> Unreached.Silent
    }
