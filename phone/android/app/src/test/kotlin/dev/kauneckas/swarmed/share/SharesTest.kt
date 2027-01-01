package dev.kauneckas.swarmed.share

import android.app.Application
import android.net.Uri
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.Executor

/** What becomes of shares, from when they come until they are dropped. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = Application::class)
class SharesTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val app: Application = RuntimeEnvironment.getApplication()
    private val safe = MadeUpSafe()
    private val folder by lazy { temporary.newFolder("share") }
    private val others by lazy { Others(temporary.newFolder("others")) }
    private val inUse = MutableStateFlow(true)

    /** Holds up every read from another app, until a test lets it go on. */
    private val held = mutableListOf<Runnable>()
    private var isHeldUp = false
    private val threads = Executor { if (isHeldUp) held += it else it.run() }

    /** How many images a decoder has got. */
    private var drawn = 0
    private val draws =
        ImageDraws {
            drawn++
            Drawn.Anew(it)
        }

    private fun TestScope.starts(): Shares {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val main =
            CoroutineScope(
                backgroundScope.coroutineContext + UnconfinedTestDispatcher(testScheduler),
            )
        val reads = ImageReads(OthersFiles(app) { Others.open() }, threads = threads)
        return Shares(
            SharesDisk(folder, safe),
            reads,
            dispatcher,
            main,
            inUse,
            draws,
        ).also { runCurrent() }
    }

    private fun TestScope.shares(
        shares: Shares,
        text: String? = null,
        vararg images: Uri,
    ) = shares.comes(Shares.Came(text, images.toList())).also { runCurrent() }

    private fun image(name: String = "image") = others.shares(name, "a picture".toByteArray())

    private val Shares.first get() = waiting.value.first?.number
    private val Shares.next get() = waiting.value.next?.number

    private fun files() = folder.list().orEmpty().sorted()

    /** That all of the last one is there, and that there was something else before it. */
    private val onlyOthers = Said(Said.Became.Kept, Missed(hasOthers = true))

    @Test
    fun `text and images are kept until they are dropped, over a new start`() =
        runTest {
            shares(starts(), "Water the roses", image(), image("another"))
            val shares = starts()
            val waits = checkNotNull(shares.waiting.value.first)
            assertTrue(waits.hasText)
            assertEquals(2, waits.images)
            assertFalse(waits.isAgain)
            assertNull(shares.said.value)
            shares.drops(waits.number)
            assertNull("at once", shares.first)
            runCurrent()
            assertEquals(emptyList<String>(), files())
            assertNull(starts().first)
        }

    @Test
    fun `before the app is open nothing is read of what waits`() =
        runTest {
            shares(starts(), "Water the roses")
            val opened = safe.opened
            inUse.value = false
            val shares = starts()
            assertNull(shares.first)
            assertEquals(opened, safe.opened)
            inUse.value = true
            runCurrent()
            assertEquals(1L, shares.first)
        }

    @Test
    fun `one that comes while the app is locked is kept at once`() =
        runTest {
            inUse.value = false
            val shares = starts()
            val taking = shares(shares, "Water the roses")
            assertTrue(taking.isCompleted)
            assertEquals(listOf("1"), files())
        }

    @Test
    fun `the first stays whatever comes, and of all newcomers there is the last`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            for (number in 2L..5) {
                shares(shares, "newcomer $number")
                assertEquals(1L to number, shares.first to shares.next)
                assertEquals(listOf("1", "$number"), files())
            }
            val again = starts()
            assertEquals(1L to 5L, again.first to again.next)
        }

    @Test
    fun `that a newcomer took the place of another is said, and is known of it from then on`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            shares(shares, "the second")
            assertNull("nothing is gone", shares.said.value)
            shares(shares, "the third")
            assertEquals(onlyOthers, shares.said.value)
            shares.knows()
            assertNull(shares.said.value)
            val waits = starts().waiting.value
            assertEquals(false, waits.first?.missed?.hasOthers)
            assertEquals(true, waits.next?.missed?.hasOthers)

            shares.drops(3)
            shares(shares, "the fourth")
            assertNull("the user dropped the one before", shares.said.value)
        }

    @Test
    fun `the user replaces the first or keeps it`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            shares(shares, "the second")
            shares.replaces(2)
            assertEquals(2L to null, shares.first to shares.next)
            runCurrent()
            assertEquals(listOf("2"), files())

            shares(shares, "the third")
            shares.drops(3)
            assertEquals(2L to null, shares.first to shares.next)
            runCurrent()
            assertEquals(listOf("2"), files())
        }

    @Test
    fun `the first stays it while it is put somewhere, and its images are drawn one by one`() =
        runTest {
            val shares = starts()
            shares(shares, "the first", image(), image("another"))
            assertNull("a newcomer is not the first", shares.placing.begins(2))
            assertNull(shares.placing.now.value)
            assertEquals(0, drawn)
            val given = checkNotNull(shares.placing.begins(1))
            assertEquals("the first", given.text)
            assertEquals(1L, shares.placing.now.value)
            assertEquals("not before they are asked for", 0, drawn)
            given.images.forEach { assertTrue(it.drawn() is Drawn.Anew) }
            assertEquals(2, drawn)

            shares(shares, "the second")
            assertEquals(1L to 2L, shares.first to shares.next)
            shares.placing.isOff(1)
            assertNull(shares.placing.now.value)
            assertEquals(
                "it may be somewhere",
                true,
                starts()
                    .waiting.value.first
                    ?.isAgain,
            )
            shares.placing.isDone(1)
            runCurrent()
            assertEquals(2L to null, shares.first to shares.next)
            assertEquals(listOf("2"), files())
        }

    @Test
    fun `one that is dropped as it is read is given to nobody`() =
        runTest {
            val shares = starts()
            shares(shares, "the first", image())
            // So the disk is not read before this waits for it.
            val given = async(start = CoroutineStart.UNDISPATCHED) { shares.placing.begins(1) }
            assertEquals(1L, shares.placing.now.value)
            shares.drops(1)
            runCurrent()
            assertNull(given.await())
            assertFalse(shares.isLost.value)
            assertNull(shares.placing.now.value)
            assertEquals(emptyList<String>(), files())
            assertEquals(0, drawn)
        }

    /** Another app can share just as the user presses. */
    @Test
    fun `a press is about the newcomer that it was asked about, and about no other`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            shares(shares, "the second")
            shares(shares, "the third")
            shares.replaces(2)
            shares.drops(2)
            runCurrent()
            assertEquals("it is still asked", 1L to 3L, shares.first to shares.next)
            assertEquals(listOf("1", "3"), files())
            shares.replaces(1)
            assertEquals(1L to 3L, shares.first to shares.next)
        }

    @Test
    fun `a newer one ends the one that is being read, and that leaves nothing`() =
        runTest {
            val shares = starts()
            isHeldUp = true
            val first = shares(shares, "the first", image())
            assertEquals(listOf("coming-0"), files())
            val second = shares(shares, "the second")
            assertTrue(first.isCancelled)
            assertTrue(second.isCompleted && !second.isCancelled)
            held.forEach(Runnable::run)
            runCurrent()
            assertEquals(listOf("1"), files())
            assertEquals(
                0,
                shares.waiting.value.first
                    ?.images,
            )
            assertEquals("and that is said", onlyOthers, shares.said.value)
        }

    @Test
    fun `one that a newer one ended is told of though the user stops that one`() =
        runTest {
            val shares = starts()
            isHeldUp = true
            shares(shares, "the first", image())
            val newer = shares(shares, "the second", image())
            shares.knows()
            newer.cancel()
            runCurrent()
            assertNull("the user stopped it", shares.said.value)

            val first = shares(shares, "the third", image())
            // Neither has gone any further before the next one is there.
            shares.comes(Shares.Came("the fourth", emptyList()))
            shares.comes(Shares.Came("the fifth", emptyList())).cancel()
            runCurrent()
            assertTrue(first.isCancelled)
            assertNull(shares.first)
            assertEquals(onlyOthers, shares.said.value)
        }

    /** It is on the disk by then, or as good as there. */
    @Test
    fun `one that is just being kept as a newer one comes is there, and so is that one`() =
        runTest {
            val shares = starts()
            safe.before = {
                safe.before = {}
                shares.comes(Shares.Came("the second", emptyList()))
            }
            shares(shares, "the first")
            assertEquals(1L to 2L, shares.first to shares.next)
            assertNull(shares.said.value)
        }

    @Test
    fun `whoever stops it is told nothing, and nothing is there`() =
        runTest {
            val shares = starts()
            isHeldUp = true
            shares(shares, "the first", image()).cancel()
            runCurrent()
            held.forEach(Runnable::run)
            assertEquals(emptyList<String>(), files())
            assertNull(shares.first)
            assertNull(shares.said.value)
        }

    @Test
    fun `what is left out is said, and is known of the share for as long as it waits`() =
        runTest {
            val shares = starts()
            val broken = others.shares("broken") { null }
            val images = List(20) { image("image-$it") } + image("one too many")
            shares(shares, "a".repeat(LONGEST_TEXT + 1), broken, *images.toTypedArray())
            val missed = Missed(hasLongText = true, tooMany = 2, unread = 1)
            assertEquals(Said(Said.Became.Kept, missed), shares.said.value)
            shares.knows()
            assertNull(shares.said.value)
            val waits = checkNotNull(starts().waiting.value.first)
            assertFalse(waits.hasText)
            assertEquals(19, waits.images)
            assertEquals(missed, waits.missed)
        }

    @Test
    fun `where nothing is left nothing waits, and why is said`() =
        runTest {
            val shares = starts()
            val broken = others.shares("broken") { null }
            val why =
                listOf(
                    Shares.Came(null, emptyList()) to Missed(),
                    Shares.Came(" \n\u200B\t", emptyList()) to Missed(),
                    Shares.Came("a".repeat(LONGEST_TEXT + 1), emptyList()) to Missed(true),
                    Shares.Came(null, listOf(broken)) to Missed(unread = 1),
                )
            for ((came, missed) in why) {
                shares.comes(came)
                runCurrent()
                assertEquals(Said(Said.Became.Nothing, missed), shares.said.value)
                shares.knows()
            }
            assertNull(shares.first)
            assertEquals(emptyList<String>(), files())
        }

    @Test
    fun `what the user has not read yet is not forgotten as the next one comes`() =
        runTest {
            val shares = starts()
            shares(shares)
            shares(shares, "a".repeat(LONGEST_TEXT + 1))
            val both = Missed(hasLongText = true, hasOthers = true)
            assertEquals(Said(Said.Became.Nothing, both), shares.said.value)
            shares(shares, "Water the roses")
            assertEquals(onlyOthers, shares.said.value)
            shares(shares, "Trim the hedge")
            assertEquals("still not read", onlyOthers, shares.said.value)
            shares.knows()
            shares.drops(2)
            shares(shares, "Paint the fence")
            assertNull(shares.said.value)
        }

    @Test
    fun `where the phone cannot keep it nothing of it is there, and what waited still is`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            safe.seals = false
            shares(shares, "the second", image())
            assertEquals(Said(Said.Became.NotKept), shares.said.value)
            assertEquals(1L to null, shares.first to shares.next)
            assertEquals(listOf("1"), files())
            safe.seals = true
            shares(shares, "the third")
            assertEquals(onlyOthers, shares.said.value)
            assertEquals(1L to 2L, shares.first to shares.next)
        }

    @Test
    fun `one whose key is gone is said to be lost, and goes once the user knows`() =
        runTest {
            shares(starts(), "the first")
            safe.replacesKey()
            val shares = starts()
            assertTrue(shares.isLost.value)
            assertNull(shares.first)
            shares(shares, "the second")
            assertEquals(2L to null, shares.first to shares.next)
            assertEquals("the next start may read it", listOf("1", "2"), files())
            shares.knowsLost()
            assertFalse(shares.isLost.value)
            runCurrent()
            assertEquals(listOf("2"), files())
            assertFalse(starts().isLost.value)
        }

    @Test
    fun `nothing of it is in what the app says of itself`() =
        runTest {
            val shares = starts()
            shares(shares, "Water the roses")
            assertFalse("roses" in "${shares.waiting.value.first} ${shares.waiting.value}")
            assertTrue(File(folder, "1/record").isFile)
        }
}
