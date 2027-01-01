package dev.kauneckas.swarmed.share

import android.net.Uri
import android.os.CancellationSignal
import android.util.Log
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.Executor
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.SynchronousQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

/**
 * Reads the images of a share out of the apps that have them, one after the other.
 *
 * **They are only counted and encrypted here, whatever they are.** Any app can start a share without the
 * user, and to look into a picture is to run Android's decoders over bytes that somebody made up. So that
 * waits until the user has chosen a place for it.
 *
 * **Another app can take as long as it likes to answer,** and nothing ends a call to it for sure. So each
 * image has a time and all of them together have one, and they are read on threads of their own, of which
 * there are three at most. A thread that waits for what the other app writes is let go by closing that. One
 * whose call never comes back is stuck. Where all three are, no image is taken until one of those apps has
 * ended, and text still is.
 *
 * **Whatever comes of asking another app stays here.** It can throw what it likes, and it can end just then,
 * which Android tells by a `RemoteException`. On a thread that has nobody above it either would end this app.
 */
internal class ImageReads(
    private val files: OthersFiles,
    private val limits: Limits = Limits(),
    /** Refuses what it has no thread for. */
    private val threads: Executor = OWN,
) {
    /** The most that is taken of one share. */
    class Limits(
        /** As many as the page's own picker takes at once. */
        val images: Int = 20,
        /** In bytes, as all below. */
        val ofOne: Long = BYTES_OF_ONE,
        val ofAll: Long = BYTES_OF_ALL,
        val timeOfOne: Duration = TIME_OF_ONE,
        val timeOfAll: Duration = TIME_OF_ALL,
    )

    /** What came of the images of one share. */
    class Came(
        /** Those that were written, by their place among all. */
        val images: List<Int>,
        val tooMany: Int,
        val tooLarge: Int,
        val unread: Int,
        /** Whether the phone could not write one of them. Then no more were read. */
        val isNotKept: Boolean,
    )

    /** Reads what is at these [addresses] into the [share], and does the waiting on [beside]. */
    suspend fun reads(
        addresses: List<Uri>,
        share: SharesDisk.Coming,
        beside: CoroutineDispatcher,
    ): Came =
        withContext(beside) {
            val begun = TimeSource.Monotonic.markNow()
            val came = mutableListOf<Took>()
            var left = limits.ofAll
            for ((place, address) in addresses.take(limits.images).withIndex()) {
                if (Took.NotKept in came) break
                val most = minOf(limits.ofOne, left)
                val time = minOf(limits.timeOfOne, limits.timeOfAll - begun.elapsedNow())
                val read = One(address, share.image(place), most).reads(time)
                came += read.took
                left -= read.size
            }
            Came(
                images = came.indices.filter { came[it] == Took.Whole },
                tooMany = (addresses.size - limits.images).coerceAtLeast(0),
                tooLarge = came.count { it == Took.TooLarge },
                unread = came.count { it == Took.Unread },
                isNotKept = Took.NotKept in came,
            )
        }

    private class Read(
        val took: Took,
        val size: Long,
    )

    /** One image. Whatever is written of it goes again if it does not come whole. */
    private inner class One(
        private val address: Uri,
        private val image: SealedImage,
        private val most: Long,
    ) {
        private val stop = CancellationSignal()

        @Volatile
        private var isWanted = true

        /** What the other app gave, from when it is open. */
        @Volatile
        private var opened: InputStream? = null

        suspend fun reads(time: Duration): Read {
            val took = if (time.isPositive()) within(time) else Took.Unread
            if (took != Took.Whole) image.delete()
            return Read(took, if (took == Took.Whole) image.size else 0)
        }

        private suspend fun within(time: Duration): Took {
            val reading = CompletableDeferred<Took>()
            return try {
                threads.execute { reading.complete(read()) }
                withTimeoutOrNull(time) { reading.await() } ?: Took.Unread
            } catch (_: RejectedExecutionException) {
                Took.Unread
            } finally {
                // Also where the user pressed Stop. The other app may heed that or not.
                isWanted = false
                stop.cancel()
                lets()
            }
        }

        /** Lets go of a thread that waits for the other app to write something. */
        private fun lets() =
            try {
                opened?.close()
            } catch (why: IOException) {
                // As it says when the other app went wrong. Nobody wants it any more in any case.
                notes(why)
            }

        /**
         * On a thread that may come back only when nobody waits for it any more. Whatever is thrown there
         * ends here: an app that is gone, one that says that this one may not read it, or no memory.
         */
        private fun read(): Took =
            try {
                written()
            } catch (expected: Throwable) {
                notes(expected)
                Took.Unread
            } finally {
                if (!isWanted) image.delete()
            }

        private fun written(): Took =
            files.open(address, stop)?.use { from ->
                opened = from
                // Whoever waited may have gone just before, and closed nothing.
                if (isWanted) image.write(from, most) { isWanted } else Took.Unread
            } ?: Took.Unread

        /** By its kind alone: the words of an exception have the address in them. */
        private fun notes(why: Throwable) {
            Log.w("Swarmed", "A shared image cannot be read: ${why.javaClass.simpleName}")
        }
    }

    private companion object {
        const val MB = 1024L * 1024
        const val BYTES_OF_ONE = 32 * MB
        const val BYTES_OF_ALL = 200 * MB

        /** A photo that is only in a cloud is fetched first by the app that shares it. */
        val TIME_OF_ONE = 30.seconds
        val TIME_OF_ALL = 60.seconds
        const val MOST_THREADS = 3
        const val IDLE_SECONDS = 5L

        /** For the whole app, as a thread that is stuck stays so whoever asks next. */
        val OWN =
            ThreadPoolExecutor(
                0,
                MOST_THREADS,
                IDLE_SECONDS,
                TimeUnit.SECONDS,
                SynchronousQueue(),
            )
    }
}
