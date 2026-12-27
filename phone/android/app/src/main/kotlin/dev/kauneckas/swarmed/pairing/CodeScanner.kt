package dev.kauneckas.swarmed.pairing

import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

/**
 * Scans a host's code with the camera.
 *
 * What scans is Google's, and is not in the app: Play services downloads it the first time anybody
 * asks for it. So it can be missing at first, for a while or for good. Only [GoogleScanner] knows
 * Google's part, and everything else is tested without it.
 */
interface CodeScanner {
    /** Looks for one code, until it has one or the user gives up. */
    suspend fun scan(): Scanned

    /** Asks for what is missing after [Scanned.NotThere]. It comes some time later, or never. */
    suspend fun fetch()
}

/** What came of a scan. */
sealed interface Scanned {
    /** What the code says, whatever code it was. */
    class Text(
        val text: String,
    ) : Scanned {
        override fun toString(): String = "Text"
    }

    /** The user closed the camera. That is no error. */
    data object GivenUp : Scanned

    /** The scanner is not on the phone, and may still come. */
    data object NotThere : Scanned

    /** The phone has no Play services, or they are off or too old: no scanner ever comes. */
    data object NoPlayServices : Scanned

    /** Play services may not use the camera. */
    data object NoCamera : Scanned

    /** Anything else, by the number that Google has for it. */
    data class Failed(
        val number: Int,
    ) : Scanned
}

/** How long a scan waits for the scanner to come. */
internal val SCANNER_WAIT = 3.minutes

/** How long it waits between two looks whether it has come. */
internal val SCANNER_PAUSE = 3.seconds

/** After how many looks the scanner is asked for again: the phone may have been offline before. */
private const val LOOKS_BEFORE_ASKING_AGAIN = 10

/**
 * Scans as soon as the scanner is there. It calls [waits] when it is not, and then looks again and
 * again until [SCANNER_WAIT] is over, which ends as [Scanned.NotThere].
 *
 * Each look opens the camera if the scanner has come. Android lets no app do that from behind, and
 * tells it nothing: so it looks only while the app is [inFront].
 */
internal suspend fun CodeScanner.scanOnceThere(
    inFront: Flow<Boolean>,
    waits: () -> Unit,
): Scanned {
    var scanned = scan()
    if (scanned == Scanned.NotThere) waits()
    val looks = (SCANNER_WAIT / SCANNER_PAUSE).toInt()
    var look = 0
    while (scanned == Scanned.NotThere && look < looks) {
        if (look % LOOKS_BEFORE_ASKING_AGAIN == 0) fetch()
        delay(SCANNER_PAUSE)
        inFront.first { it }
        scanned = scan()
        look++
    }
    return scanned
}
