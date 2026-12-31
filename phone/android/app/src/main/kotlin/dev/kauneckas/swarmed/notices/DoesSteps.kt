package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.Pushes
import dev.kauneckas.swarmed.rust.WaitingKind
import java.util.UUID

/**
 * Does what [next] says for one host, one step after the other. Each time it goes by what is kept just
 * then, and a step that the disk does not take is not done.
 *
 * **What a host does not answer may be done all the same.** So only a refusal, and what was not sent, says
 * that it does not have the address that it was told.
 */
internal class DoesSteps(
    private val addresses: PushAddresses,
    private val disk: NoticesDisk,
    /** That of the app. */
    private val version: String,
    /** Makes up the name of an instance. */
    private val fresh: () -> String = { UUID.randomUUID().toString() },
) {
    /** How it goes on after a step. */
    private sealed interface After {
        data object Next : After

        /** The host has to be asked again how notices stand. */
        data object Again : After

        /** Until something changes, or there is another link. With what is in the way, if it is known. */
        class Rest(
            val found: NoticesStand? = null,
        ) : After
    }

    /**
     * All that there is to do, with the host only over a [link]. It gives what is in the way at the end, or
     * null if nothing is known to be.
     *
     * The host is asked again at most [MOST_TIMES_AGAIN] over one link. One that goes on contradicting
     * itself would else have the phone get one address after the other. What is in the way then is not known.
     */
    suspend fun all(
        link: Link?,
        off: () -> Set<WaitingKind>,
        answered: () -> Unit,
    ): NoticesStand? {
        // What is over waits for no link.
        goesOn { steps(null, null, off()) }
        if (link == null || disk.now.value.isGone) return null
        var after: After
        do {
            after = asks(link.host, off, answered)
        } while (after == After.Again && link.timesAgain++ < MOST_TIMES_AGAIN)
        return (after as? After.Rest)?.found
    }

    private suspend fun asks(
        host: Pushes,
        off: () -> Set<WaitingKind>,
        answered: () -> Unit,
    ): After =
        when (val said = host.pushStanding()) {
            is PushStood.Stands -> {
                answered()
                val isKept = disk.change { it.heard(said, version) }
                if (isKept) goesOn { steps(host, said, off()) } else After.Rest()
            }

            is PushFailed -> {
                After.Rest(said.found())
            }
        }

    private suspend fun goesOn(step: suspend () -> After): After {
        var after: After = After.Next
        while (after == After.Next) after = step()
        return after
    }

    private suspend fun steps(
        host: Pushes?,
        said: PushStood.Stands?,
        off: Set<WaitingKind>,
    ): After {
        var next: Step? = null
        val isKept = disk.change { kept -> kept.next(said, off, fresh).also { next = it }.first }
        return when (val step = next.takeIf { isKept }) {
            is Step.GivesUp -> {
                addresses.giveUp(step.instance)
                keeps { it.without(step.instance) }
            }

            is Step.GetsAddress -> {
                gets(step.instance)
            }

            is Step.Tells -> {
                if (host == null) After.Rest() else tells(host, step, off)
            }

            // If it did not hear, it still says over the next link that it has an address.
            is Step.Ends -> {
                host?.pushEnd()
                After.Rest()
            }

            is Step.Rests, null -> {
                After.Rest()
            }
        }
    }

    private suspend fun gets(instance: Instance): After =
        when (val got = addresses.address(instance)) {
            is AddressGot.Got -> keeps { kept -> kept.at(instance.name) { with(got.address) } }
            is AddressGot.NoPlayServices -> After.Rest(NoticesStand.NoPlayServices)
            is AddressGot.NotReached -> After.Rest(NoticesStand.GoogleNotReached)
        }

    private suspend fun tells(
        host: Pushes,
        step: Step.Tells,
        off: Set<WaitingKind>,
    ): After {
        val name = step.before.instance.name
        val came = host.pushRegister(step.registration)
        val refused = if (came.status() == NEVER_TAKEN) Refused(off, version) else null
        val isKept =
            disk.change { kept ->
                kept.at(name) {
                    ifAsIn(step.before) {
                        when {
                            came is PushDone.Done -> taken(off)
                            came.isNotDone() -> asBefore(step.before, refused)
                            else -> this
                        }
                    }
                }
            }
        return when {
            !isKept -> After.Rest()
            came is PushFailed && came.status() == STANDS_OTHERWISE -> After.Again
            came is PushFailed && refused == null -> After.Rest(came.found())
            else -> After.Next
        }
    }

    private suspend fun keeps(does: (KeptNotices) -> KeptNotices): After =
        if (disk.change(does)) After.Next else After.Rest()

    private companion object {
        const val MOST_TIMES_AGAIN = 2
    }
}
