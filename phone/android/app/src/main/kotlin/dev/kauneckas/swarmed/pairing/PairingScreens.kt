package dev.kauneckas.swarmed.pairing

import android.content.ClipboardManager
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import dev.kauneckas.swarmed.Body
import dev.kauneckas.swarmed.CodePicture
import dev.kauneckas.swarmed.EndedPicture
import dev.kauneckas.swarmed.MainButton
import dev.kauneckas.swarmed.Page
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.SecondButton
import dev.kauneckas.swarmed.WorkingPicture
import dev.kauneckas.swarmed.decoration
import dev.kauneckas.swarmed.list.HostList
import dev.kauneckas.swarmed.list.RemovedRow

/** Draws where a pairing stands. */
@Composable
internal fun PairingScreen(
    step: Step,
    pairer: Pairer,
    list: HostList,
) {
    // An ending may follow another: each begins at its top, however far the last was scrolled.
    key(step) {
        when (step) {
            is Step.Start -> StartScreen(pairer, list)
            is Step.WaitingForScanner -> WaitingForScannerScreen(pairer)
            is Step.Calling -> CallingScreen(pairer)
            is Step.Number -> NumberScreen(step, pairer)
            is Step.Over -> OverScreen(step, pairer)
            is Step.Naming -> NamingScreen(step, pairer, list.all.collectAsState().value)
        }
    }
}

/** What shows a code on a host without a window. */
private const val PAIR_COMMAND = "swarmed device pair --app"

@Composable
private fun StartScreen(
    pairer: Pairer,
    list: HostList,
) {
    val all by list.all.collectAsState()
    val removed by list.removed.collectAsState()
    Page(
        heading = stringResource(R.string.start_heading),
        picture = decoration { CodePicture() },
        actions = {
            NothingScanned(pairer)
            ScanButton(pairer, first = true)
            PasteButton(pairer, first = false)
        },
    ) {
        // With a host left the list has them. First, since nothing else in the app says it here.
        if (all.isEmpty()) {
            for (host in removed) key(host.id) { RemovedRow(host) { list.knows(host.id) } }
        }
        Body(stringResource(R.string.start_body, PAIR_COMMAND))
        NameField(
            name = pairer.phoneName,
            onName = pairer::namePhone,
            label = stringResource(R.string.phone_name),
            hint = stringResource(R.string.phone_name_hint),
        )
    }
}

@Composable
private fun WaitingForScannerScreen(pairer: Pairer) {
    Page(
        heading = stringResource(R.string.scanner_heading),
        picture = { WorkingPicture() },
        // The camera opens by itself, and only while the user has the app before them.
        staysOn = true,
        actions = {
            PasteButton(pairer, first = true)
            StopButton(pairer)
        },
    ) {
        Body(stringResource(R.string.scanner_body))
    }
}

@Composable
private fun CallingScreen(pairer: Pairer) {
    Page(
        heading = stringResource(R.string.calling_heading),
        picture = { WorkingPicture() },
        // The number comes by itself, and has to be seen when it does.
        staysOn = true,
        actions = { StopButton(pairer) },
    ) {
        Body(stringResource(R.string.calling_body))
    }
}

/** Nothing here turns: it is the user who is waited for. */
@Composable
private fun NumberScreen(
    step: Step.Number,
    pairer: Pairer,
) {
    Page(
        heading = stringResource(R.string.number_heading),
        picture = { Number(step.number) },
        // Android cuts an app off from the network once the screen is dark, and the yes would come
        // late.
        staysOn = true,
        actions = { StopButton(pairer) },
    ) {
        Body(stringResource(R.string.number_body))
        Body(
            if (step.hostName.isEmpty()) {
                stringResource(R.string.number_host_unnamed)
            } else {
                stringResource(R.string.number_host, step.hostName)
            },
        )
        Body(stringResource(R.string.number_waits))
    }
}

@Composable
private fun Number(number: String) {
    // By itself TalkBack would say "four thousand eight hundred and fifteen".
    val spoken = stringResource(R.string.number_spoken, number.toList().joinToString(", "))
    val largest = MaterialTheme.typography.displayLarge
    Text(
        text = number,
        modifier = Modifier.semantics { contentDescription = spoken },
        // Smaller only where it would not fit: a host may choose a longer one some day.
        autoSize = TextAutoSize.StepBased(SMALLEST_NUMBER, largest.fontSize),
        letterSpacing = 0.1.em,
        maxLines = 1,
        // A line height of its own size: a fixed one grows otherwise than the text does with the
        // user's font size, and would leave the number less room the larger it is to be.
        style = largest.copy(lineHeight = 1.15.em, fontFeatureSettings = "tnum"),
    )
}

/** Sixteen characters, the most there can be, fit in it on a small phone with the largest text. */
private val SMALLEST_NUMBER = 10.sp

@Composable
private fun OverScreen(
    step: Step.Over,
    pairer: Pairer,
) {
    if (step.ending is Ending.KeyNotFound) {
        KeyNotFoundScreen(step, pairer)
        return
    }
    val words = step.ending.words()
    val pasteFirst =
        step.ending is Ending.NothingPasted || step.ending is Ending.NoScan.NoPlayServices
    Page(
        heading = words.heading,
        picture = decoration { EndedPicture() },
        actions = {
            NothingScanned(pairer)
            if (step.canTryAgain) {
                MainButton(stringResource(R.string.same_code), pairer::tryAgain)
            }
            if (pasteFirst) PasteButton(pairer, first = true)
            ScanButton(pairer, first = !step.canTryAgain && !pasteFirst)
            if (!pasteFirst) PasteButton(pairer, first = false)
        },
    ) {
        Body(words.body)
        words.more?.let { Body(it) }
    }
}

/** Its room is kept while it is not there, right above what to press then. */
@Composable
private fun NothingScanned(pairer: Pairer) {
    val said by pairer.nothingScanned.collectAsState()
    val text = stringResource(R.string.nothing_scanned)
    Text(
        text = if (said) text else "",
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun ScanButton(
    pairer: Pairer,
    first: Boolean,
) {
    val opening by pairer.opening.collectAsState()
    val busy = stringResource(R.string.scan_opening).takeIf { opening }
    val text = stringResource(R.string.scan)
    if (first) {
        MainButton(text, pairer::scan, busy)
    } else {
        SecondButton(text, pairer::scan, busy)
    }
}

@Composable
private fun PasteButton(
    pairer: Pairer,
    first: Boolean,
) {
    val clipboard = LocalContext.current.getSystemService(ClipboardManager::class.java)
    val paste = { pairer.paste(clipboard.pasted()) }
    val text = stringResource(R.string.paste)
    if (first) MainButton(text, paste) else SecondButton(text, paste)
}

@Composable
private fun StopButton(pairer: Pairer) {
    SecondButton(stringResource(R.string.stop), pairer::back)
}
