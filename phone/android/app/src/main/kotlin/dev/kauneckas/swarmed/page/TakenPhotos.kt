package dev.kauneckas.swarmed.page

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.core.content.FileProvider
import java.io.File
import java.util.UUID
import kotlin.time.Duration.Companion.minutes

/** A picture that a camera app writes, or is about to. */
internal class TakenPhoto(
    val file: File,
    /** Where the camera app writes it and the page reads it. */
    val address: Uri,
)

/**
 * The folder for the pictures that the phone's camera takes for a page. A camera app hands a whole
 * picture over in one way only: it writes it into a file that the app names.
 *
 * **None stays.** Nobody says when the page has read one, and it reads several one after the other. So
 * each goes [LONGEST] after the page got it, by its own time. All of them go with the page, and at each
 * start of the app, since Android can end it while the camera is open.
 *
 * **That time goes on while Android holds the app still or the phone sleeps.** A delayed message comes
 * late then, as its clock stands still in a sleep. So the time is looked at again as the app comes
 * back to the front ([overGo]).
 *
 * The folder itself stays. A camera that is still open when its picture is not wanted any more could
 * else not write it, and many a camera app then neither closes nor says why.
 */
internal class TakenPhotos(
    private val app: Context,
) {
    private val folder = File(app.cacheDir, "camera")
    private val later = Handler(Looper.getMainLooper())

    /** A place for the next picture. Its name says nothing. */
    fun next(): TakenPhoto {
        folder.mkdirs()
        val file = File(folder, "${UUID.randomUUID()}.jpg")
        return TakenPhoto(file, FileProvider.getUriForFile(app, app.packageName + PROVIDER, file))
    }

    fun goes(photo: TakenPhoto) {
        photo.file.delete()
    }

    fun goesLater(photo: TakenPhoto) {
        ends[photo.file] = SystemClock.elapsedRealtime() + LONGEST.inWholeMilliseconds
        later.postDelayed({ goes(photo) }, LONGEST.inWholeMilliseconds)
    }

    /** Deletes each whose time is over, though no message came yet or it was written after that. */
    fun overGo() {
        val now = SystemClock.elapsedRealtime()
        ends.filterValues { it <= now }.keys.forEach(File::delete)
    }

    fun allGo() {
        folder.listFiles().orEmpty().forEach(File::delete)
    }

    companion object {
        /** Longer than a page takes for as many photos as one message holds. */
        val LONGEST = 10.minutes

        /**
         * When each goes, by the clock that runs on in a sleep. There is one for the whole app, as
         * there is one folder: what a page has left there outlives its chooser.
         *
         * None is ever taken out. A camera can be open for longer than [LONGEST] after its page has
         * gone, and what it writes then is still to be found by [overGo]. No name comes twice, so
         * one that stays here does no harm.
         */
        private val ends = mutableMapOf<File, Long>()

        /** What the manifest has after the app's ID. */
        private const val PROVIDER = ".photos"
    }
}

/**
 * By this a camera app writes its picture into the app's folder, at the one address that it was given
 * and for as long as it is open. What it can lead to is in `res/xml/taken_photos.xml`: that folder.
 *
 * A class of our own, as androidx asks for: some phones do not start its own under that name.
 */
internal class TakenPhotosProvider : FileProvider()
