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
 * kinds it [accepts], whether it asks for the camera ([takesOne]) and whether it is also to write to
 * what it gets ([writes]) are as WebView tells them.
 *
 * **Photos and nothing else,** by the one name for them that the page itself uses: no other files, no
 * folder and no place to save something. Whatever a page writes in another way is something else, and
 * nothing of what it wrote goes on from here.
 *
 * **To read, and never to write.** A field only reads. `showOpenFilePicker` comes here too, and what
 * it opens WebView lets a page write to without asking anybody. In a trial that let it through, with
 * WebView 149, a photo from Android's photo picker could not be written to. One from the file screen
 * could, which takes the picker's place on a phone without one: the page's words stood in the place of
 * the photo.
 *
 * [leavesOut] does not take the function from every frame, so it is refused here, by two signs. It
 * always asks to write, which Android tells from 17 on. And WebView names the kinds for it by their
 * endings, such as `.jpg`, whatever the page wrote. So it is in the source of each version that was
 * looked at, from 132 on.
 */
internal fun photosWanted(
    mode: Int,
    accepts: List<String>,
    takesOne: Boolean,
    writes: Boolean,
): PhotosWanted? {
    val onlyPhotos = accepts.isNotEmpty() && accepts.all { it == PHOTOS }
    return when {
        !onlyPhotos || writes -> null
        mode == FileChooserParams.MODE_OPEN && takesOne -> PhotosWanted.Taken
        mode == FileChooserParams.MODE_OPEN -> PhotosWanted.One
        mode == FileChooserParams.MODE_OPEN_MULTIPLE && !takesOne -> PhotosWanted.Several
        else -> null
    }
}

/** The one name for photos that the page uses. */
internal const val PHOTOS = "image/*"
