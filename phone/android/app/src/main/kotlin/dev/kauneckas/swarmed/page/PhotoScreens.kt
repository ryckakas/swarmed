package dev.kauneckas.swarmed.page

import android.content.ClipData
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.TakePicture

/** The other apps' screens in which the user picks photos or takes one: how to ask, and what comes. */
internal class PhotoScreens(
    /** An activity. */
    private val screen: Context,
) {
    /** What opens the one for what is [wanted]. It is the camera's if there is a place for its [photo]. */
    fun toChoose(
        wanted: PhotosWanted,
        photo: TakenPhoto?,
    ): Intent =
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

    /**
     * The photos that the user picked, of those that were [wanted].
     *
     * **What comes is not trusted.** WebView reads every address that the app itself could read, and any
     * app can be the one that the user picks with: see [isOthers].
     */
    fun pickedIn(
        result: ActivityResult,
        wanted: PhotosWanted,
    ): List<Uri> {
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

    private companion object {
        val PICTURES = PickVisualMediaRequest(PickVisualMedia.ImageOnly)
        val ONE = PickVisualMedia()

        /** About as many as one message holds. The page says what does not fit. */
        val SEVERAL = PickMultipleVisualMedia(20)
    }
}
