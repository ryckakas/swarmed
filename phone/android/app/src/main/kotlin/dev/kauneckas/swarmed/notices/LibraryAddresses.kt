package dev.kauneckas.swarmed.notices

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.ConcurrentHashMap
import kotlin.time.Duration.Companion.seconds

/**
 * The addresses that the push library gives out. It answers by a broadcast ([PushReceiver]), or not at
 * all. So each call waits for that here, and at most [LONGEST].
 */
internal class LibraryAddresses(
    private val library: () -> PushLibrary,
    /** Where the disk may be read and written. */
    private val beside: CoroutineDispatcher,
) : PushAddresses {
    /** Who waits for an answer, by the names of the instances. */
    private val waiting = ConcurrentHashMap<String, CompletableDeferred<AddressGot>>()

    override suspend fun address(instance: Instance): AddressGot {
        val answer = CompletableDeferred<AddressGot>()
        waiting[instance.name] = answer
        try {
            val isAsked = withContext(beside) { library().register(instance) }
            val got = if (isAsked) withTimeoutOrNull(LONGEST) { answer.await() } else null
            return got ?: AddressGot.NotReached
        } finally {
            waiting.remove(instance.name, answer)
        }
    }

    override suspend fun giveUp(instance: Instance) = forgets(instance.name)

    /** The same for one that is on no host's file any more. */
    suspend fun forgets(name: String) = withContext(beside) { library().unregister(name) }

    /** What the library [got] for the instance of this [name]. It says whether somebody waited for that. */
    fun answered(
        name: String,
        got: AddressGot,
    ): Boolean = waiting.remove(name)?.complete(got) == true

    companion object {
        /** The library itself gives Google 14 seconds. */
        val LONGEST = 20.seconds
    }
}
