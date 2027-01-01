package dev.kauneckas.swarmed.share

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.addCallback
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import dev.kauneckas.swarmed.Frame
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.SwarmedTheme
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Where Android's share menu leads. It takes in what another app shares, opens the app as its icon does, and
 * is gone.
 *
 * **It is apart from [MainActivity],** which looks at no intent, and so stays the one screen behind the
 * lock. This one is behind no lock: it says nothing of a host or of what was shared, and never tells the lock
 * that it is there. So it neither opens the app nor keeps it open.
 *
 * **Any app can start it, with whatever it likes.** So:
 *
 * - Only what [shared] says is read of the intent. It is never started, passed on or logged, and nothing in
 *   it is opened as a screen.
 * - The app is opened by an intent of its own that has nothing of the other one. It leaves what lies over the
 *   app's screen, such as Google's scanner in the middle of a pairing, unlike a pressed notice.
 *
 * **It stays until all images are read,** since the right to do so ends with it. That is the only time that
 * there is something to see of it.
 */
class ShareReceived : ComponentActivity() {
    private val app get() = application as SwarmedApp
    private var taking: Job? = null

    /** Whether this share was taken in before Android made this screen anew. */
    private var wasTaken = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        wasTaken = savedInstanceState?.getBoolean(TAKEN) ?: false
        val came = if (wasTaken) null else intent.shared()
        if (came == null) {
            finish()
            return
        }
        val takes = app.shares.comes(came)
        if (came.images.isEmpty()) {
            opensApp()
        } else {
            taking = takes
            staysUntil(takes)
        }
    }

    private fun staysUntil(takes: Job) {
        enableEdgeToEdge()
        val stops = {
            takes.cancel()
            finish()
        }
        onBackPressedDispatcher.addCallback(this) { stops() }
        setContent {
            val rust by app.rust.collectAsState()
            SwarmedTheme { Frame(app.version, rust) { TakingScreen(stops) } }
        }
        lifecycleScope.launch {
            takes.join()
            wasTaken = true
            // A newer share has ended this one, and leads to the app itself. And whoever has left meanwhile
            // finds it there when they come.
            val isWanted =
                !takes.isCancelled && lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
            if (isWanted) opensApp() else finish()
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(TAKEN, wasTaken)
    }

    override fun onDestroy() {
        super.onDestroy()
        // Nothing can be read any more from now on.
        taking?.cancel()
    }

    private fun opensApp() {
        startActivity(
            Intent(this, MainActivity::class.java)
                .setAction(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        finish()
    }

    private companion object {
        const val TAKEN = "taken"
    }
}

/**
 * What this intent shares, or null if it is none that Android's share menu sends.
 *
 * Of its declared type only counts whether that is an image's: then its addresses are read, and a text beside
 * them. Of any other it is the text alone, since the address of another file would only turn out to be no
 * image once the user has chosen a place for it.
 */
internal fun Intent.shared(): Shares.Came? {
    val isImage = orNull { type }.orEmpty().startsWith("image/")
    val text = orNull { getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString() }
    return when (action) {
        Intent.ACTION_SEND -> Shares.Came(text, images(isImage) { listOfNotNull(oneAddress()) })
        Intent.ACTION_SEND_MULTIPLE -> Shares.Came(text, images(isImage) { addresses() })
        else -> null
    }
}

private fun images(
    isImage: Boolean,
    read: () -> List<Uri>,
): List<Uri> = if (isImage) orNull(read).orEmpty() else emptyList()

private fun Intent.oneAddress(): Uri? =
    IntentCompat.getParcelableExtra(this, Intent.EXTRA_STREAM, Uri::class.java)

private fun Intent.addresses(): List<Uri> =
    IntentCompat
        .getParcelableArrayListExtra(this, Intent.EXTRA_STREAM, Uri::class.java)
        .orEmpty()
        // Before Android 13 there may be anything in it.
        .filterIsInstance<Uri>()

/** What [read] gives. To unpack what another app has packed can end in any way, and counts as nothing then. */
private fun <T> orNull(read: () -> T?): T? =
    try {
        read()
    } catch (expected: RuntimeException) {
        Log.w("Swarmed", "What was shared cannot be read: ${expected.javaClass.simpleName}")
        null
    }
