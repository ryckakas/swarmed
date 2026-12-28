package dev.kauneckas.swarmed.page

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.ValueCallback
import android.widget.Toast
import androidx.activity.result.ActivityResult
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.activity.result.contract.ActivityResultContracts.TakePicture
import androidx.annotation.StringRes
import dev.kauneckas.swarmed.R

/**
 * Has the user pick photos for the page in one WebView, or take one: in Android's own picker and in the
 * phone's camera app, for neither of which the app needs a permission.
 *
 * - **WebView is answered exactly once,** with null where nothing comes. A second answer throws. One
 *   that comes after the page has gone would end the choice of the page after it, so it is given as
 *   the page goes ([pageGoes]).
 * - **That answer does not always reach the page.** WebView looks for the frame that asked, and drops
 *   the answer if a load anew has put another in its place. It then counts the choice as open for as
 *   long as it lives, and refuses each later one without a word to the app. The refusals were seen
 *   with WebView 149, and the reason was read in its source. So a page that loads anew while the user
 *   chooses gets another WebView ([PageClient.onPageStarted]). **One gap is left:** what the user picks
 *   just as a load puts the new frame there, and before WebView tells of the page, is answered into
 *   nothing, and nobody is choosing any more by then. In this WebView the plus then does nothing
 *   again. It takes a pick within a few passes of the main loop.
 * - **One choice is open at a time.** Whatever a page asks for meanwhile it does not get.
 * - **What comes may be for nobody.** Android can end the app while the user chooses, and the page can
 *   be loaded anew. Android keeps the result then, and hands it to whoever registers next by the same
 *   [KEY]. So there is one key, and what nobody waits for is dropped, which the user is told if there
 *   was something.
 * - **A new one closes the one before it** on the same activity. They share the key, and whichever
 *   lets go of it takes it from both: the other then throws as it opens something. Nothing else has
 *   the one before be closed in time. Where one host's page follows another's, the screens end the
 *   one and begin the other in one go, and which of them is done first is not given ([PageOnScreen]).
 * - **One that is closed does nothing any more,** though its WebView can go on for a moment. Its page
 *   gets nothing, and what is in the folder by then is the next page's.
 * - **What comes is not trusted.** WebView reads every address that the app itself could read, and any
 *   app can be the one that the user picks with: see [isOthers].
 * - **None of it is logged,** nor the reason why something failed, which can have an address in it.
 */
internal class PhotoChooser(
    /** An activity. */
    private val screen: Context,
    private val registry: ActivityResultRegistry,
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
    private var open: Choice? = null
    private val isClosed get() = last[registry] !== this

    init {
        last[registry]?.close()
        last[registry] = this
    }

    // The last of these, since a result that waited already comes while this is made.
    private val launcher = registry.register(KEY, StartActivityForResult(), ::comes)

    /**
     * Has the user choose what is [wanted], or refuses it, and gives [page] what comes of it.
     *
     * **Whatever a page asks for comes through here,** before anything opens. WebView does not say
     * which frame asks: one in the page can do so too, after a touch in it. So a check of who asks
     * belongs here, and nowhere else.
     */
    fun asks(
        wanted: PhotosWanted?,
        page: ValueCallback<Array<Uri>>,
    ) {
        if (wanted == null || open != null || isClosed) {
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
            launcher.launch(choice.screen())
            true
        } catch (_: ActivityNotFoundException) {
            false
        } catch (_: SecurityException) {
            // The app that would do it lets no other open it.
            false
        }

    private fun Choice.screen(): Intent =
        when {
            photo != null -> cameraFor(photo.address)
            wanted == PhotosWanted.Several -> SEVERAL.createIntent(screen, PICTURES)
            else -> ONE.createIntent(screen, PICTURES)
        }

    /** The camera may read and write this one address. From Android 18 on it has to be said. */
    private fun cameraFor(address: Uri): Intent =
        TakePicture().createIntent(screen, address).apply {
            clipData = ClipData.newRawUri("", address)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }

    private fun comes(result: ActivityResult) {
        val choice = open
        open = null
        if (choice == null) {
            taken.allGo()
            if (result.resultCode == Activity.RESULT_OK) says(R.string.photos_lost)
        } else {
            val photos = choice.photo?.let { takenAs(it, result) } ?: choice.pickedIn(result)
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

    private fun Choice.pickedIn(result: ActivityResult): List<Uri> {
        val picked =
            if (wanted == PhotosWanted.Several) {
                SEVERAL.parseResult(result.resultCode, result.data)
            } else {
                listOfNotNull(ONE.parseResult(result.resultCode, result.data))
            }
        return picked.filter(::isOthers)
    }

    /**
     * Whether [address] is one of another app's, which gives the app what is there or does not. Any
     * other could be a file of this app's own, such as what it keeps of a host.
     */
    private fun isOthers(address: Uri): Boolean {
        // As Android reads it to find who gives it: what is before the last @ names a user of the
        // phone, in whatever way it is written.
        val authority = address.authority.orEmpty().substringAfterLast('@')
        val gives = screen.packageManager.resolveContentProvider(authority, 0)
        return address.scheme == ContentResolver.SCHEME_CONTENT &&
            authority.isNotEmpty() && gives?.packageName != screen.packageName
    }

    /**
     * The page that asked is gone, or about to go, and with it all that was taken for it. True if the
     * user was still choosing for it: its WebView may have nothing chosen any more then.
     */
    fun pageGoes(): Boolean {
        if (isClosed) return false
        val choice = open
        open = null
        // The camera that is still open can write it after this.
        choice?.photo?.let(taken::goesLater)
        taken.allGo()
        choice?.page?.onReceiveValue(null)
        return choice != null
    }

    /** To be called before the WebView is destroyed, which could not be answered any more. */
    override fun close() {
        if (isClosed) return
        pageGoes()
        launcher.unregister()
        last -= registry
    }

    private fun says(
        @StringRes line: Int,
    ) = Toast.makeText(screen, line, Toast.LENGTH_LONG).show()

    private companion object {
        const val KEY = "photos"

        /** The one of each activity that is not closed yet. It goes from here as it closes. */
        val last = mutableMapOf<ActivityResultRegistry, PhotoChooser>()

        val PICTURES = PickVisualMediaRequest(PickVisualMedia.ImageOnly)
        val ONE = PickVisualMedia()

        /** About as many as one message holds. The page says what does not fit. */
        val SEVERAL = PickMultipleVisualMedia(20)
    }
}
