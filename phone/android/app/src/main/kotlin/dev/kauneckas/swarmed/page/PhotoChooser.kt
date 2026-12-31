package dev.kauneckas.swarmed.page

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.ValueCallback
import android.widget.Toast
import androidx.activity.result.ActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.annotation.StringRes
import dev.kauneckas.swarmed.R

/**
 * Has the user pick photos for the page in one WebView, or take one: in Android's own picker and in the
 * phone's camera app, for neither of which the app needs a permission.
 *
 * - **WebView is answered exactly once,** with null where nothing comes. A second answer throws. One
 *   that comes after the page has gone would end the choice of the page after it, so it is given as
 *   the page goes ([pageGoes]), and as another host's page is shown ([letsGo]).
 * - **That answer does not always reach the page.** WebView looks for the frame that asked, and drops
 *   the answer if a load anew has put another in its place. It then counts the choice as open for as
 *   long as it lives, and refuses each later one without a word to the app. The refusals were seen
 *   with WebView 149, and the reason was read in its source. So a page that loads anew while the user
 *   chooses gets another WebView ([PageClient.onPageStarted]). **One gap is left:** what the user picks
 *   just as a load puts the new frame there, and before WebView tells of the page, is answered into
 *   nothing, and nobody is choosing any more by then. In this WebView the plus then does nothing
 *   again. It takes a pick within a few passes of the main loop.
 * - **WebView can drop the page's field before the app is asked,** and another press of the plus helps
 *   then, unlike in that gap. While more than four choices of a page and its frames wait for an
 *   answer, it drops the next one: no event comes to the page, and the app hears nothing of it. That
 *   was seen with WebView 149, and the reason was read in Chromium's source
 *   (`ChromeClientImpl::OpenFileChooser`). Only a frame that keeps asking brings it about, and only for
 *   the seconds in which a touch on it counts.
 * - **One choice is open at a time.** Whatever a page asks for meanwhile it does not get.
 * - **What comes may be for nobody.** Android can end the app while the user chooses, the page can be
 *   loaded anew, and another host can be shown. Android keeps the result then, and hands it to whoever
 *   registers next by the same [KEY]. So there is one key, and what nobody waits for is dropped, which
 *   the user is told if there was something.
 * - **The one whose host is shown has the key,** of all that there are on the same activity. If two
 *   had it, whichever let go of it would take it from both, and the other would throw as it opens
 *   something. So one that takes it has the one before let go first ([takesKey]). Which of two pages
 *   hears first that another host is shown is not given ([PageOnScreen]), and either order is right.
 * - **One without the key opens nothing,** and its page gets nothing. It can have the key back.
 * - **What comes is not trusted:** see [PhotoScreens.pickedIn].
 * - **None of it is logged,** nor the reason why something failed, which can have an address in it.
 */
internal class PhotoChooser(
    /** An activity. */
    private val screen: Context,
    private val registry: ActivityResultRegistry,
    /** Called right before another app opens, behind which Android may end this one. */
    private val leaves: () -> Unit = {},
) : AutoCloseable {
    /** What the user is choosing now, and who waits for it. */
    private class Choice(
        val wanted: PhotosWanted,
        /** Where the camera's picture is to be. */
        val photo: TakenPhoto?,
        val page: ValueCallback<Array<Uri>>,
    )

    // Not the activity, which a picture would hold for as long as it has.
    private val taken = TakenPhotos(screen.applicationContext)
    private val others = PhotoScreens(screen)
    private var open: Choice? = null

    /** What opens the other screens, or null as long as this has not the key. */
    private var launcher: ActivityResultLauncher<Intent>? = null

    /**
     * The page's host is shown. A result that waited already comes right in here. Not as this is made:
     * by then the page may be one that waits, and would take the key from the one that is shown.
     */
    fun takesKey() {
        if (launcher != null) return
        holders[registry]?.letsGo()
        holders[registry] = this
        launcher = registry.register(KEY, StartActivityForResult(), ::comes)
    }

    /** Another host is shown. What was taken for the page before stays, as it may still read it. */
    fun letsGo() {
        val had = launcher ?: return
        givesUp()
        had.unregister()
        launcher = null
        holders -= registry
    }

    /**
     * Has the user choose what is [wanted], or refuses it, and gives [page] what comes of it.
     *
     * **Whatever a page asks for comes through here,** before anything opens. By then it is known to be
     * the page itself that asks, and none of the frames in it ([PageLoads.photosFor]).
     */
    fun asks(
        wanted: PhotosWanted?,
        page: ValueCallback<Array<Uri>>,
    ) {
        if (wanted == null || open != null || launcher == null) {
            page.onReceiveValue(null)
            return
        }
        val photo = if (wanted == PhotosWanted.Taken) taken.next() else null
        val choice = Choice(wanted, photo, page)
        open = choice
        if (!opens(choice)) {
            open = null
            page.onReceiveValue(null)
            says(if (photo == null) R.string.photos_no_picker else R.string.photos_no_camera)
        }
    }

    /** It is only found out by trying: from Android 11 on an app is not told which others there are. */
    private fun opens(choice: Choice): Boolean =
        try {
            leaves()
            launcher?.launch(others.toChoose(choice.wanted, choice.photo))
            true
        } catch (_: ActivityNotFoundException) {
            false
        } catch (_: SecurityException) {
            // The app that would do it lets no other open it.
            false
        }

    private fun comes(result: ActivityResult) {
        val choice = open
        open = null
        if (choice == null) {
            taken.overGo()
            if (result.resultCode == Activity.RESULT_OK) says(R.string.photos_lost)
        } else {
            val photos =
                choice.photo?.let { takenAs(it, result) } ?: others.pickedIn(result, choice.wanted)
            choice.page.onReceiveValue(photos.toTypedArray().takeIf { it.isNotEmpty() })
        }
    }

    /** Goes by the file, since a camera app can say that it took a picture and have written none. */
    private fun takenAs(
        photo: TakenPhoto,
        result: ActivityResult,
    ): List<Uri> {
        val isDone = result.resultCode == Activity.RESULT_OK
        val isThere = isDone && photo.file.length() > 0
        if (isThere) taken.goesLater(photo) else taken.goes(photo)
        if (isDone && !isThere) says(R.string.photos_none_taken)
        return listOf(photo.address).filter { isThere }
    }

    /**
     * The page that asked is gone, or about to go, and with it all that was taken for it. True if the
     * user was still choosing for it: its WebView may have nothing chosen any more then.
     */
    fun pageGoes(): Boolean = givesUp().also { taken.allOfPageGo() }

    /** Answers what is open with nothing, and says whether there was something. */
    private fun givesUp(): Boolean {
        val choice = open ?: return false
        open = null
        choice.photo?.let(taken::isUnwanted)
        choice.page.onReceiveValue(null)
        return true
    }

    /** To be called before the WebView is destroyed, which could not be answered any more. */
    override fun close() {
        pageGoes()
        letsGo()
    }

    private fun says(
        @StringRes line: Int,
    ) = Toast.makeText(screen, line, Toast.LENGTH_LONG).show()

    private companion object {
        const val KEY = "photos"

        /** The one that has the key, for each activity. It goes from here as it lets go of that. */
        val holders = mutableMapOf<ActivityResultRegistry, PhotoChooser>()
    }
}
