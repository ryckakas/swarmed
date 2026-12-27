package dev.kauneckas.swarmed.pairing

import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Status
import com.google.mlkit.common.MlKitException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/** The wait for a scanner that is not there yet, and what Google's failures mean. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class CodeScannerTest {
    private val scanner = ComesLater()
    private val inFront = MutableStateFlow(true)
    private var waited = 0

    @Test
    fun `a scanner that is there scans at once, and nobody waits`() =
        runTest {
            scanner.comes = 0.seconds
            assertEquals("a code", (scan() as Scanned.Text).text)
            assertEquals(0L, currentTime)
            assertEquals(0, waited)
            assertEquals(0, scanner.askedFor)
        }

    @Test
    fun `one that is missing is asked for, and opens within three seconds of having come`() =
        runTest {
            scanner.comes = 10.seconds
            assertEquals("a code", (scan() as Scanned.Text).text)
            assertEquals(12.seconds.inWholeMilliseconds, currentTime)
            assertEquals(1, waited)
            assertEquals(1, scanner.askedFor)
        }

    @Test
    fun `one that does not come is given up after three minutes, and was asked for again`() =
        runTest {
            assertEquals(Scanned.NotThere, scan())
            assertEquals(3.minutes.inWholeMilliseconds, currentTime)
            assertEquals(1, waited)
            assertEquals(6, scanner.askedFor)
        }

    @Test
    fun `the wait can be stopped, and then looks no more`() =
        runTest {
            val scan = async { scan() }
            advanceTimeBy(20.seconds)
            scan.cancelAndJoin()
            val looks = scanner.looks
            advanceTimeBy(10.minutes)
            assertEquals(looks, scanner.looks)
        }

    /** Android opens no camera for an app that is behind, and says nothing of it. */
    @Test
    fun `it looks only while the app is in front`() =
        runTest {
            scanner.comes = 10.seconds
            val scan = async { scan() }
            runCurrent()
            inFront.value = false
            advanceTimeBy(1.minutes)
            assertEquals(1, scanner.looks)
            assertFalse(scan.isCompleted)

            inFront.value = true
            runCurrent()
            assertEquals("a code", (scan.await() as Scanned.Text).text)
        }

    @Test
    fun `each failure of Google's scanner has its meaning`() {
        val meant =
            mapOf(
                MlKitException.CODE_SCANNER_UNAVAILABLE to Scanned.NotThere,
                MlKitException.CODE_SCANNER_CANCELLED to Scanned.GivenUp,
                // What the phone's Back comes as.
                MlKitException.INTERNAL to Scanned.GivenUp,
                MlKitException.CODE_SCANNER_CAMERA_PERMISSION_NOT_GRANTED to Scanned.NoCamera,
                MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD to
                    Scanned.NoPlayServices,
                MlKitException.CODE_SCANNER_PIPELINE_INFERENCE_ERROR to
                    Scanned.Failed(MlKitException.CODE_SCANNER_PIPELINE_INFERENCE_ERROR),
            )
        assertEquals(meant, meant.mapValues { scannedAfter(MlKitException("a test", it.key)) })

        val offline = ApiException(Status(CommonStatusCodes.API_NOT_CONNECTED))
        assertEquals(Scanned.NoPlayServices, scannedAfter(offline))
        val other = ApiException(Status(CommonStatusCodes.INTERNAL_ERROR))
        assertEquals(Scanned.Failed(CommonStatusCodes.INTERNAL_ERROR), scannedAfter(other))
        assertTrue(scannedAfter(null) is Scanned.Failed)
    }

    @Test
    fun `no text shows what was scanned`() {
        assertEquals("Text", Scanned.Text("a secret").toString())
    }

    private suspend fun TestScope.scan(): Scanned {
        scanner.now = { currentTime }
        return scanner.scanOnceThere(inFront) { waited++ }
    }

    /** A scanner that comes [comes] after the start, or never. */
    private class ComesLater : CodeScanner {
        var comes = 1_000.minutes
        var now = { 0L }
        var looks = 0
        var askedFor = 0

        override suspend fun scan(): Scanned {
            looks++
            val there = now() >= comes.inWholeMilliseconds
            return if (there) Scanned.Text("a code") else Scanned.NotThere
        }

        override suspend fun fetch() {
            askedFor++
        }
    }
}
