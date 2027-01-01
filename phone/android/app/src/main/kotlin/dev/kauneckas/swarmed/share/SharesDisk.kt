package dev.kauneckas.swarmed.share

import android.util.Base64
import dev.kauneckas.swarmed.hosts.KeySafe
import dev.kauneckas.swarmed.page.deleteAll
import dev.kauneckas.swarmed.page.json
import dev.kauneckas.swarmed.page.padded
import dev.kauneckas.swarmed.page.putInPlace
import dev.kauneckas.swarmed.page.readOrNull
import dev.kauneckas.swarmed.page.syncNames
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException

/**
 * What the phone keeps of shares, in a [folder] of their own. It is for one thread at a time, but for what
 * a [Coming] writes.
 *
 * - **Each share is a folder that is named by its number,** and there all at once: it is written beside
 *   ([Coming]) and gets its name last. It goes all at once too, as its name is taken away first. So
 *   whenever the app is killed, a share is either there or not.
 * - **The lowest number is the share that waits, and the highest the newcomer** that would take its place.
 *   So nothing has to be moved when either goes. Between them is only a newcomer that another took the
 *   place of just as the app was killed.
 * - **All of it is encrypted.** The record has the text and a key made for this share alone, and is sealed by
 *   the Keystore. The images are encrypted with that key, since the Keystore is slow with so much. What is
 *   left to see is how many images there are, about how large, and when they came.
 */
internal class SharesDisk(
    private val folder: File,
    private val safe: KeySafe,
) {
    /** What there is. */
    class Found(
        /** From the lowest number to the highest. */
        val shares: List<Share>,
        /** The numbers of those that cannot be read, be it for now or for good. */
        val unread: List<Long>,
    )

    /** What is in a share. */
    class Given(
        val text: String?,
        val images: List<SealedImage>,
    )

    /** What is in the record of a share. */
    private class Record(
        val text: String?,
        /** By the number that each had as it came, which its file is named by too. */
        val images: List<Int>,
        val key: ByteArray,
        val missed: Missed,
    )

    /** The highest number that there was since the app started. */
    private var last = 0L
    private var begun = 0

    /** What is there as the app starts. What was only half written, or half deleted, goes. */
    fun found(): Found {
        val all = folder.listFiles().orEmpty()
        all.filter { it.number() == null }.forEach(::deleteAll)
        val numbers = all.mapNotNull { it.number() }.sorted()
        last = maxOf(last, numbers.lastOrNull() ?: 0)
        val records = numbers.associateWith { record(it) }
        val shares = records.mapNotNull { (number, record) -> record?.share(number) }
        shares.drop(1).dropLast(1).forEach { deletes(it.number) }
        val kept = listOfNotNull(shares.firstOrNull(), shares.drop(1).lastOrNull())
        return Found(kept, numbers.filter { records[it] == null })
    }

    /** A share that is just being read. Whatever becomes of it, [Coming.goes] has to follow. */
    fun begins(): Coming = Coming(File(folder, "$COMING${begun++}"))

    /** Has [number] be gone, also if the phone loses its power right after. */
    fun deletes(number: Long) {
        val gone = File(folder, "$GONE$number")
        deleteAll(gone)
        // Where that is not possible its files go one by one.
        val its = folderOf(number)
        val isGone = its.renameTo(gone)
        if (isGone) syncNames(folder)
        deleteAll(if (isGone) gone else its)
    }

    /**
     * What is in the share with this [number], for a page that is to put it somewhere, or null if it cannot
     * be read. From here on the phone knows it as one that may have been put somewhere already
     * ([Share.isAgain]), also if it loses its power right after.
     */
    fun gives(number: Long): Given? {
        val its = folderOf(number)
        // Deleting works where the disk is full, too.
        File(its, FRESH).delete()
        syncNames(its)
        return record(number)?.let { record ->
            val images = record.images.map { SealedImage(File(its, "$it"), record.key, it) }
            Given(record.text, images)
        }
    }

    private fun folderOf(number: Long) = File(folder, "$number")

    private fun Record.share(number: Long) =
        Share(
            number = number,
            hasText = text != null,
            images = images.size,
            missed = missed,
            isAgain = !File(folderOf(number), FRESH).exists(),
        )

    private fun record(number: Long): Record? =
        readOrNull {
            safe.open(File(folderOf(number), RECORD).readBytes(), BOUND_TO)?.let { recordIn(it) }
        }

    /** One that is being written, beside those that are there. */
    inner class Coming(
        private val beside: File,
    ) {
        private val key = SealedImage.newKey()

        init {
            // Where that fails nothing can be written there either, which is told then.
            beside.mkdirs()
        }

        /** Where the image with this [number] goes. It is for any thread. */
        fun image(number: Int) = SealedImage(File(beside, "$number"), key, number)

        /** Keeps it, with these [images], or gives null if the phone cannot do that. */
        fun isKept(
            text: String?,
            images: List<Int>,
            missed: Missed,
        ): Share? {
            val record = Record(text, images, key, missed)
            val number = last + 1
            if (!(isWritten(record) && beside.renameTo(folderOf(number)))) return null
            syncNames(folder)
            last = number
            return record.share(number)
        }

        private fun isWritten(record: Record): Boolean {
            val sealed = safe.seal(textOf(record).padded(), BOUND_TO)
            val isWritten =
                sealed != null &&
                    putInPlace(File(beside, FRESH)) {} &&
                    putInPlace(File(beside, RECORD)) { it.write(sealed) }
            if (isWritten) syncNames(beside)
            return isWritten
        }

        /** Deletes whatever of it was not kept. */
        fun goes() = deleteAll(beside)
    }

    private fun textOf(record: Record): String =
        json(record.text?.length ?: 0) {
            name(FORMAT).value(FORMAT_NUMBER)
            record.text?.let { name(TEXT).value(it) }
            name(IMAGES).beginArray()
            record.images.forEach { value(it) }
            endArray()
            name(KEY).value(Base64.encodeToString(record.key, Base64.NO_WRAP))
            name(LONG_TEXT).value(record.missed.hasLongText)
            name(TOO_MANY).value(record.missed.tooMany)
            name(TOO_LARGE).value(record.missed.tooLarge)
            name(UNREAD).value(record.missed.unread)
            name(OTHERS).value(record.missed.hasOthers)
        }

    private fun recordIn(bytes: ByteArray): Record {
        val fields = JSONObject(String(bytes))
        // A newer app wrote it, and this one would misread the rest.
        if (fields.getLong(FORMAT) != FORMAT_NUMBER) throw JSONException("another format")
        val images = fields.getJSONArray(IMAGES)
        return Record(
            text = if (fields.has(TEXT)) fields.getString(TEXT) else null,
            images = List(images.length(), images::getInt),
            key =
                try {
                    Base64.decode(fields.getString(KEY), Base64.NO_WRAP)
                } catch (why: IllegalArgumentException) {
                    throw IOException(why)
                },
            missed =
                Missed(
                    hasLongText = fields.getBoolean(LONG_TEXT),
                    tooMany = fields.getInt(TOO_MANY),
                    tooLarge = fields.getInt(TOO_LARGE),
                    unread = fields.getInt(UNREAD),
                    hasOthers = fields.getBoolean(OTHERS),
                ),
        )
    }

    private companion object {
        const val COMING = "coming-"
        const val GONE = "gone-"
        const val RECORD = "record"

        /** An empty file that is there until a page is given the share. */
        const val FRESH = "fresh"
        val BOUND_TO = "share".toByteArray()

        const val FORMAT = "format"
        const val FORMAT_NUMBER = 1L
        const val TEXT = "text"
        const val IMAGES = "images"
        const val KEY = "key"
        const val LONG_TEXT = "long_text"
        const val TOO_MANY = "too_many"
        const val TOO_LARGE = "too_large"
        const val UNREAD = "unread"
        const val OTHERS = "others"

        /** By its name, or null for what is no share. */
        fun File.number(): Long? = name.toLongOrNull()?.takeIf { it > 0 && "$it" == name }
    }
}
