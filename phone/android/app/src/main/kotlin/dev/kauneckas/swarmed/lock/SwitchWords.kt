package dev.kauneckas.swarmed.lock

import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.lock.SwitchStands.Says

/** What the lock's row in the list of hosts says below its name, on this [android]. */
@Composable
internal fun Says.said(android: Int = Build.VERSION.SDK_INT): String =
    sentences(android).map { stringResource(it) }.joinToString(" ")

/**
 * All that the row can say on this phone. It keeps the room of the longest of them, so that nothing
 * moves as the lock is turned off or on.
 */
@Composable
internal fun allThatTheRowSays(android: Int = Build.VERSION.SDK_INT): List<String> =
    Says.entries.map { it.said(android) }

/** Where the lock costs the user their screenshots, that is said beside it: to turn it off helps. */
private fun Says.sentences(android: Int): List<Int> =
    when (this) {
        Says.On -> {
            val on = listOf(R.string.lock_row_on)
            if (hidesThePictureAlone(android)) on else on + R.string.lock_row_no_screenshots
        }

        Says.Off -> {
            listOf(R.string.lock_row_off)
        }

        Says.NoScreenLock -> {
            listOf(R.string.lock_row_no_screen_lock)
        }

        Says.NotKept -> {
            listOf(R.string.lock_row_not_kept)
        }

        Says.CannotAsk -> {
            listOf(R.string.lock_row_cannot_ask)
        }
    }
