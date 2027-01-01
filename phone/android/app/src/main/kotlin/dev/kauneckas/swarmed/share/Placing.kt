package dev.kauneckas.swarmed.share

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * The share that a page is just putting somewhere: from when it asks for what is in it until it says that all
 * of it is there, or that it is not. While that goes on the app asks nothing about it, such as whether
 * another is to take its place.
 *
 * It is for any thread, unlike [Shares]: one thing that it is told follows the other on the main thread.
 */
internal class Placing(
    private val scope: CoroutineScope,
    private val opens: suspend (Long) -> Content?,
    private val drops: (Long) -> Unit,
) {
    /** What is in a share. */
    class Content(
        val text: String?,
        val images: List<SharedImage>,
    )

    private val under = MutableStateFlow<Long?>(null)

    /** The number of the share, or null as long as none is being put anywhere. */
    val now: StateFlow<Long?> = under.asStateFlow()

    /**
     * What is in the share with this [number], for a page that is to put it somewhere, or null if that is not
     * the one that waits or cannot be read. The page has to say what became of it, or somebody for it.
     */
    suspend fun begins(number: Long): Content? =
        scope
            .async {
                under.value = number
                opens(number).also { if (it == null) under.compareAndSet(number, null) }
            }.await()

    /** It is where the user wanted it, and the phone need not keep it any more. */
    fun isDone(number: Long) {
        scope.launch {
            drops(number)
            under.compareAndSet(number, null)
        }
    }

    /** It is not, or nobody knows. So it goes on to wait. */
    fun isOff(number: Long) {
        scope.launch { under.compareAndSet(number, null) }
    }
}
