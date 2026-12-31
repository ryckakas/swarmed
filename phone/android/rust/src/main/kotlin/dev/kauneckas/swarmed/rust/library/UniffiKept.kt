package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.copiesOneByOne
import dev.kauneckas.swarmed.rust.generated.AskException
import dev.kauneckas.swarmed.rust.generated.Broken
import dev.kauneckas.swarmed.rust.generated.CameOfException
import dev.kauneckas.swarmed.rust.generated.InternalException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.withContext
import dev.kauneckas.swarmed.rust.generated.Kept as RustKept

/**
 * After [end] every call still has its answer, so what Rust gave is not closed there: that is left
 * to UniFFI, which lets go of it once nobody has this any more.
 */
internal class UniffiKept(
    private val kept: RustKept,
) : Kept {
    override val standing: Flow<Standing> =
        flow {
            kept.standings().use { standings ->
                while (true) emit(standings.next()?.told() ?: break)
            }
        }.orBroke("Kept.standing") { it }

    override val relays: Flow<RelaysTold> =
        flow {
            kept.relays().use { relays ->
                while (true) emit(relays.next()?.told() ?: break)
            }
        }.orBroke("Kept.relays") { it }

    override suspend fun ask(request: Request): Asked =
        withContext(copiesOneByOne) {
            orBroke("Kept.ask", { it }) {
                try {
                    val most = request.atMost?.toULong()
                    val answer = kept.ask(request.what.asked(), request.press?.asked(), most)
                    Asked.Answered(answer.told())
                } catch (error: AskException) {
                    error.told()
                }
            }
        }

    /** Closed as soon as nobody collects it, which has the host stop telling. */
    override val events: Flow<Heard> =
        flow<Heard> {
            kept.events().use { events ->
                while (true) emit(Heard.Line(events.next() ?: break))
            }
        }.catch { error -> emit(whyNoEvents(error)) }

    override suspend fun cameOf(press: Press): CameOf =
        withContext(copiesOneByOne) {
            orBroke("Kept.cameOf", { it }) {
                try {
                    kept.cameOf(press.asked()).told()
                } catch (error: CameOfException) {
                    error.told()
                }
            }
        }

    override suspend fun pushStanding(): PushStood =
        pushAsked("Kept.pushStanding", { it }) { kept.pushStanding().told() }

    override suspend fun pushRegister(to: PushRegistration): PushDone =
        pushAsked("Kept.pushRegister", { it }) {
            kept.pushRegister(to.asked())
            PushDone.Done
        }

    override suspend fun pushEnd(): PushDone =
        pushAsked("Kept.pushEnd", { it }) {
            kept.pushEnd()
            PushDone.Done
        }

    override suspend fun pushTry(): PushTried =
        pushAsked("Kept.pushTry", { it }) { kept.pushTry().told() }

    override fun tryNow() = orLog("Kept.tryNow") { kept.tryNow() }

    override fun rest() = orLog("Kept.rest") { kept.rest() }

    override fun end() = orLog("Kept.end") { kept.end() }
}

private fun whyNoEvents(error: Throwable): AskFailed =
    when (error) {
        is AskException -> error.told()
        is Broken -> error.told()
        is InternalException -> Broke("Kept.events")
        else -> throw error
    }
