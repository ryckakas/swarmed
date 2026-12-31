package dev.kauneckas.swarmed.page

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.TakePicture
import dev.kauneckas.swarmed.share.isOthers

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
        return picked.filter(screen::isOthers)
    }

    private companion object {
        val PICTURES = PickVisualMediaRequest(PickVisualMedia.ImageOnly)
        val ONE = PickVisualMedia()

        /** About as many as one message holds. The page says what does not fit. */
        val SEVERAL = PickMultipleVisualMedia(20)
    }
}
