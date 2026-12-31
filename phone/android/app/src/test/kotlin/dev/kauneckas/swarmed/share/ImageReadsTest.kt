package dev.kauneckas.swarmed.share

import android.app.Application
import android.net.Uri
import android.os.DeadObjectException
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowLog
import java.io.File
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.SynchronousQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlin.time.measureTime

/**
 * What is read of the images of a share, from an app that answers as it likes. None of these is a picture,
 * and each is taken all the same: nothing looks at what it is before the user has chosen a place.
 */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class ImageReadsTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val app: Application = RuntimeEnvironment.getApplication()
    private val others by lazy { Others(temporary.newFolder("others")) }
    private val folder by lazy { temporary.newFolder("share") }
    private val share by lazy { SharesDisk(folder, MadeUpSafe()).begins() }
    private val files = OthersFiles(app) { Others.open() }

    /** What went through a thread of its own, which ends the app on a phone. */
    private val uncaught = Collections.synchronizedList(mutableListOf<Throwable>())
    private val threads =
        ThreadPoolExecutor(0, 3, 1, TimeUnit.SECONDS, SynchronousQueue()) { does ->
            Thread(does).apply {
                isDaemon = true
                setUncaughtExceptionHandler { _, why -> uncaught += why }
            }
        }

    /** Holds up an app that never answers, until the test is over. */
    private val never = CountDownLatch(1)

    @After
    fun ends() {
        never.countDown()
        threads.shutdown()
    }

    private fun reads(
        addresses: List<Uri>,
        limits: ImageReads.Limits = ImageReads.Limits(),
        beside: CoroutineDispatcher = Dispatchers.IO,
    ) = runBlocking { ImageReads(files, limits, threads).reads(addresses, share, beside) }

    private fun images(count: Int): List<Uri> =
        List(count) { others.shares("image-$it", "image $it".toByteArray()) }

    private fun stuck(name: String): Uri =
        others.shares(name) {
            never.await()
            null
        }

    private fun assertHas(
        number: Int,
        text: String,
    ) = assertArrayEquals(text.toByteArray(), share.image(number).read())

    private fun written() =
        folder
            .walk()
            .filter(File::isFile)
            .map { it.name }
            .toList()
            .sorted()

    @Test
    fun `each is taken as it is, in the order in which they came`() {
        val came = reads(images(20))
        assertEquals((0 until 20).toList(), came.images)
        for (number in came.images) assertHas(number, "image $number")
        assertEquals(listOf(0, 0, 0), listOf(came.tooMany, came.tooLarge, came.unread))
    }

    @Test
    fun `of more than twenty the rest is not even opened, and is counted`() {
        val came = reads(images(23))
        assertEquals(20, came.images.size)
        assertEquals(3, came.tooMany)
        assertEquals(20, others.asked.size)
    }

    @Test
    fun `one that cannot be read leaves the others, and nothing of its own`() {
        val refused = others.shares("refused") { throw SecurityException("nobody should see this") }
        val broken = others.shares("broken") { error("the same") }
        val empty = others.shares("empty", ByteArray(0))
        val (first, last) = images(2)
        val came = reads(listOf(first, refused, broken, empty, "file:///x".let(Uri::parse), last))
        assertEquals(listOf(0, 5), came.images)
        assertEquals(4, came.unread)
        assertHas(5, "image 1")
        assertEquals(listOf("0", "5"), written())
        val said = ShadowLog.getLogs().filter { it.tag == "Swarmed" }.map { it.msg }
        assertTrue("$said", said.any { "SecurityException" in it })
        assertTrue("$said", said.none { "nobody" in it || Others.AUTHORITY in it })
    }

    /** Android tells by the first that the other app has ended while it was asked. */
    @Test
    fun `whatever is thrown as another app is asked, it ends there and nobody waits for it`() {
        val all =
            listOf(DeadObjectException(), OutOfMemoryError("made up"), Exception("nobody's own"))
        val gone = all.mapIndexed { at, why -> others.shares("gone-$at") { throw why } }
        val took =
            measureTime {
                val came = reads(gone + images(1))
                assertEquals(listOf(3), came.images)
                assertEquals(3, came.unread)
            }
        assertTrue("$took", took < 8.seconds)
        assertEquals(emptyList<Throwable>(), uncaught)
        assertEquals(listOf("3"), written())
    }

    @Test
    fun `one is too large by what it gives, and all of them together are too`() {
        val limits = ImageReads.Limits(ofOne = 100, ofAll = 300)
        val large = others.shares("large", ByteArray(101))
        val sizes =
            listOf(100, 100, 20).mapIndexed { at, size -> others.shares("$at", ByteArray(size)) }
        val came =
            reads(
                sizes.take(2) + large + others.shares("no more", ByteArray(90)) + sizes[2],
                limits,
            )
        assertEquals("what is around each counts too", listOf(0, 1, 4), came.images)
        assertEquals(2, came.tooLarge)
        assertEquals(listOf("0", "1", "4"), written())
    }

    @Test
    fun `an app that never answers has its time, and the next one its turn`() {
        val limits = ImageReads.Limits(timeOfOne = 200.milliseconds)
        val took =
            measureTime {
                val came = reads(listOf(stuck("stuck")) + images(1), limits)
                assertEquals(listOf(1), came.images)
                assertEquals(1, came.unread)
            }
        assertTrue("$took", took < 8.seconds)
    }

    @Test
    fun `where three threads are stuck no more are begun, and nobody waits for that`() {
        val quick = ImageReads.Limits(timeOfOne = 50.milliseconds)
        assertEquals(3, reads(List(3) { stuck("stuck-$it") }, quick).unread)
        val took = measureTime { assertEquals(2, reads(images(2)).unread) }
        assertTrue("$took", took < 5.seconds)
        assertEquals(3, threads.activeCount)
    }

    @Test
    fun `all together have a time too`() {
        val limits = ImageReads.Limits(timeOfOne = 100.milliseconds, timeOfAll = 150.milliseconds)
        val came = reads(List(3) { stuck("stuck-$it") } + images(2), limits)
        assertEquals(emptyList<Int>(), came.images)
        assertEquals(5, came.unread)
    }

    @Test
    fun `where the phone cannot write one no more are read`() {
        folder.walkBottomUp().filter { it != folder }.forEach(File::delete)
        share.goes()
        val came = reads(images(3))
        assertTrue(came.isNotKept)
        assertEquals(1, others.asked.size)
    }

    @Test
    fun `whoever stops it leaves nothing of the image that was being read`() {
        stopsInTheMiddle()
        assertFalse(written().any())
    }

    private fun stopsInTheMiddle(beside: CoroutineDispatcher = Dispatchers.IO) =
        runBlocking {
            val images = ImageReads(files, threads = threads)
            val reading = launch { images.reads(listOf(stuck("x")), share, beside) }
            while (others.asked.isEmpty()) delay(10.milliseconds)
            reading.cancelAndJoin()
        }
}
