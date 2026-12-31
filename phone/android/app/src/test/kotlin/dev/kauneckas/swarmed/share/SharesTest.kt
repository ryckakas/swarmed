package dev.kauneckas.swarmed.share

import android.app.Application
import android.net.Uri
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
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
            assertEquals(missed, (shares.said.value as Said.NotAll).missed)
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
            shares(shares)
            assertTrue((shares.said.value as Said.Nothing).missed.isNone)
            shares(shares, " \n\u200B\t")
            assertTrue((shares.said.value as Said.Nothing).missed.isNone)
            shares(shares, "a".repeat(LONGEST_TEXT + 1))
            assertTrue((shares.said.value as Said.Nothing).missed.hasLongText)
            shares(shares, null, others.shares("broken") { null })
            assertEquals(1, (shares.said.value as Said.Nothing).missed.unread)
            assertNull(shares.first)
            assertEquals(emptyList<String>(), files())
        }

    @Test
    fun `where the phone cannot keep it nothing of it is there, and what waited still is`() =
        runTest {
            val shares = starts()
            shares(shares, "the first")
            safe.seals = false
            shares(shares, "the second", image())
            assertEquals(Said.NotKept, shares.said.value)
            assertEquals(1L to null, shares.first to shares.next)
            assertEquals(listOf("1"), files())
            safe.seals = true
            shares(shares, "the third")
            assertNull(shares.said.value)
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
