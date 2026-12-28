package dev.kauneckas.swarmed.page

import android.webkit.WebChromeClient.FileChooserParams

/** What a page may have the user hand it from the phone. */
internal enum class PhotosWanted {
    /** One that the phone has. */
    One,

    /** Several that the phone has. */
    Several,

    /** One that the user takes now, with the phone's camera app. */
    Taken,
}

/**
 * What a page wants that opens a field for files, or null if it does not get that. The [mode], the
 * kinds it [accepts] and whether it asks for the camera ([takesOne]) are as WebView tells them.
 *
 * **Photos and nothing else,** by the one word for them that the page itself uses: no other files, no
 * folder and no place to save something. Whatever a page writes in another way is something else, and
 * nothing of what it wrote goes on from here.
 */
internal fun photosWanted(
    mode: Int,
    accepts: List<String>,
    takesOne: Boolean,
): PhotosWanted? {
    val onlyPhotos = accepts.isNotEmpty() && accepts.all { it == PHOTOS }
    return when {
        !onlyPhotos -> null
        mode == FileChooserParams.MODE_OPEN && takesOne -> PhotosWanted.Taken
        mode == FileChooserParams.MODE_OPEN -> PhotosWanted.One
        mode == FileChooserParams.MODE_OPEN_MULTIPLE && !takesOne -> PhotosWanted.Several
        else -> null
    }
}

private const val PHOTOS = "image/*"
