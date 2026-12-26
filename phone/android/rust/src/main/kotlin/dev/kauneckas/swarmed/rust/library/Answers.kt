package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.generated.AskException
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.CameOfException
import dev.kauneckas.swarmed.rust.generated.Answer as RustAnswer
import dev.kauneckas.swarmed.rust.generated.CameOf as RustCameOf
import dev.kauneckas.swarmed.rust.generated.Press as RustPress
import dev.kauneckas.swarmed.rust.generated.Request as RustRequest

internal fun Request.What.asked(): RustRequest =
    when (this) {
        is Request.What.File -> RustRequest.File(path)
        is Request.What.View -> RustRequest.View(path)
        is Request.What.Listing -> RustRequest.Listing
        is Request.What.Call -> RustRequest.Call(command, arguments)
    }

internal fun Press.asked() = RustPress(key, run)

internal fun RustAnswer.told() = Answer(status.toInt(), headers, body)

internal fun AskException.told(): AskFailed =
    when (this) {
        is AskException.NotSent -> AskFailed.NotSent
        is AskException.NoAnswer -> AskFailed.NoAnswer
        is AskException.NotDone -> AskFailed.NotDone
        is AskException.AnswerGone -> AskFailed.AnswerGone
        is AskException.NotPaired -> AskFailed.NotPaired
        is AskException.TooLarge -> AskFailed.TooLarge
        is AskException.NotUnderstood -> AskFailed.NotUnderstood
        is AskException.Refused -> AskFailed.Refused(status.toInt(), error)
        is AskException.Broke -> Broke(place)
    }

internal fun RustCameOf.told(): CameOf =
    when (this) {
        is RustCameOf.Done -> CameOf.Done(answer.told())
        is RustCameOf.NotDone -> CameOf.NotDone
        is RustCameOf.AnswerGone -> CameOf.AnswerGone
        is RustCameOf.AnotherRun -> CameOf.AnotherRun
    }

internal fun CameOfException.told(): CameOf =
    when (this) {
        is CameOfException.NotSent -> CameOf.NotSent
        is CameOfException.NoAnswer -> CameOf.NoAnswer
        is CameOfException.NotPaired -> CameOf.NotPaired
        is CameOfException.TooLarge -> CameOf.TooLarge
        is CameOfException.NotUnderstood -> CameOf.NotUnderstood
        is CameOfException.Refused -> CameOf.Refused(status.toInt(), error)
        is CameOfException.Broke -> Broke(place)
    }

internal fun Broken.told(): Broke =
    when (this) {
        is Broken.Broke -> Broke(place)
    }
