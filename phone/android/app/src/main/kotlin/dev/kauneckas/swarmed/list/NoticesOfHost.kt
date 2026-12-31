package dev.kauneckas.swarmed.list

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.notices.Notices
import dev.kauneckas.swarmed.notices.NoticesStand
import dev.kauneckas.swarmed.rememberTries
import kotlinx.coroutines.launch

/**
 * The row of the notices of this [host], as they stand.
 *
 * **Android asks whether the app may show any as the user turns them on,** and only then. Whatever the
 * answer is, they are on after it: the row says if Android lets none through, and leads to where that is
 * changed. Android itself asks no more after the second no, and answers for the user.
 */
@Composable
internal fun NoticesOfHost(
    host: KnownHost,
    notices: Notices,
) = key(host.id) {
    val screen = LocalContext.current
    val scope = rememberCoroutineScope()
    val stand by remember { notices.stand(host.id) }.collectAsState(notices.standsNow(host.id))
    var came by remember { mutableStateOf<NoticesCame?>(null) }
    var wasPressed by remember { mutableStateOf(false) }
    val tries = rememberTries { came = notices.tries(host.id).inTheRow() }

    fun turns(isOn: Boolean) {
        scope.launch {
            notices.looksAnew()
            came = NoticesCame.NotKept.takeIf { !notices.turns(host.id, isOn) }
        }
    }

    val asks = rememberLauncherForActivityResult(RequestPermission()) { turns(isOn = true) }
    NoticesRow(
        host = host.name,
        shows =
            NoticesRowShows(
                stand = stand,
                came = came?.takeIf { it == NoticesCame.NotKept || stand is NoticesStand.On },
                isTrying = tries.goOn,
                wasPressed = wasPressed,
            ),
        presses =
            NoticesPresses(
                onTurn = { isOn ->
                    wasPressed = true
                    if (isOn && asksForNotices()) asks.launch(SHOW_NOTICES) else turns(isOn)
                },
                onTry = {
                    wasPressed = true
                    came = null
                    tries.start()
                },
                onSettings = { opensSettings(screen) },
            ),
    )
}

/** Before Android 13 every app may show notices until the user says otherwise. */
private fun asksForNotices() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

/** By its word, since Android 12 and older have no name for it. */
private const val SHOW_NOTICES = "android.permission.POST_NOTIFICATIONS"

/** Where Android has the notices of this app. What the user did there is looked at as they are back. */
private fun opensSettings(screen: Context) {
    val itsNotices =
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE, screen.packageName)
    try {
        screen.startActivity(itsNotices)
    } catch (_: ActivityNotFoundException) {
        // A phone without that page has the same in the app's own, which every Android has.
        val app = Uri.fromParts("package", screen.packageName, null)
        screen.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, app))
    }
}
