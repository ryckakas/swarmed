package dev.kauneckas.swarmed.share

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Reads what other apps share as it comes, one at a time, and has what the user has yet to know of that. All
 * of it is for the main thread, as [Shares] is.
 *
 * **None goes without a word** ([Missed.hasOthers]), since any app can have the next one follow at once: not
 * one that a newer one ended or took the place of, and not what was to be said of one before the next came.
 * What is said of the next one says that too. Only what the user stopped or dropped is not told.
 */
internal class Arriving(
    private val images: ImageReads,
    /** Where images are waited for, and what is left of them is deleted. */
    private val beside: CoroutineDispatcher,
    private val scope: CoroutineScope,
    private val begins: suspend () -> SharesDisk.Coming,
    /** Has the phone keep it, and gives what is missing then, or null if the phone cannot keep it. */
    private val keeps: suspend (Read) -> Missed?,
) {
    /** What was read of a share. */
    class Read(
        val share: SharesDisk.Coming,
        val text: String?,
        val images: List<Int>,
        val missed: Missed,
    )

    /** Why a share is not read any further. Where the user stopped it there is nothing to say. */
    private class NewerCame : CancellationException("a newer share came")

    /** The share that is being read. */
    private var coming: Job? = null
    private val over = MutableStateFlow<Said?>(null)

    /** What the user has to know of the share that came last, and that there was something before it. */
    val said: StateFlow<Said?> = over.asStateFlow()

    /** The user has read what is [said]. */
    fun knows() {
        over.value = null
    }

    /** Takes in what another app shared, until this is cancelled or a newer one comes. */
    fun comes(came: Shares.Came): Job {
        coming?.cancel(NewerCame())
        // It begins right here, or one that is ended before that would go without a word.
        return scope
            .launch(start = CoroutineStart.UNDISPATCHED) { takes(came) }
            .also { coming = it }
    }

    private suspend fun takes(came: Shares.Came) {
        var isOver = false
        try {
            val share = begins()
            try {
                says(becomes(came, share))
                isOver = true
            } finally {
                withContext(NonCancellable + beside) { share.goes() }
            }
        } catch (newer: NewerCame) {
            if (!isOver) over.value = (over.value ?: Said(Said.Became.Kept)).withOthers()
            throw newer
        }
    }

    /** Says what became of a share, beside what the user has not read yet of those before it. */
    private fun says(said: Said) {
        val all = if (over.value == null) said else said.withOthers()
        over.value = all.takeUnless { it == Said(Said.Became.Kept) }
    }

    private suspend fun becomes(
        came: Shares.Came,
        share: SharesDisk.Coming,
    ): Said {
        val text = came.text?.let(::plainText)
        val read = images.reads(came.images, share, beside)
        val missed =
            Missed(
                hasLongText = came.text != null && text == null,
                tooMany = read.tooMany,
                tooLarge = read.tooLarge,
                unread = read.unread,
            )
        val isNothing = text.isNullOrBlank() && read.images.isEmpty()
        return when {
            read.isNotKept -> Said(Said.Became.NotKept)
            isNothing -> Said(Said.Became.Nothing, missed)
            else -> isKept(Read(share, text?.ifBlank { null }, read.images, missed))
        }
    }

    private suspend fun isKept(read: Read): Said =
        keeps(read)?.let { Said(Said.Became.Kept, it) } ?: Said(Said.Became.NotKept)
}
