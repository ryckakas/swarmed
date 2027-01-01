package dev.kauneckas.swarmed.share

import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import androidx.core.net.toUri
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.io.File

/** Another app that shares images, by [OthersProvider], which answers as each address says. */
internal class OthersOnAndroid {
    private val test = InstrumentationRegistry.getInstrumentation()
    private val app = test.targetContext
    private val resolver = app.contentResolver
    private var files = 0

    /** An address of a file with these [bytes]. */
    fun whole(bytes: ByteArray): Uri = has("whole", bytes)

    /** An address that gives the first half of these [bytes], and then ends as if that were all. */
    fun half(bytes: ByteArray): Uri = has("half", bytes)

    /** An address that gives one byte after the other, for as long as somebody reads. */
    fun endless(): Uri = address("endless", "none")

    /** An address that gives something to read from, into which nobody ever writes anything. */
    fun silent(): Uri = address("silent", "none")

    /** An address by which that app ends as it is asked. Android starts it anew for the next question. */
    fun ends(): Uri = address("ends", "none")

    /** An address that gives what this app has opened itself: [file]. */
    fun handed(file: File): Uri {
        val open = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
        val with = Bundle().apply { putParcelable(HANDED, open) }
        resolver.call(address(HANDED, "it"), HANDED, null, with)
        return address(HANDED, "it")
    }

    fun forgetsAll() {
        resolver.delete(address("whole", "all"), null, null)
    }

    private fun has(
        how: String,
        bytes: ByteArray,
    ): Uri {
        val name = "${files++}.jpg"
        checkNotNull(resolver.openOutputStream(address("whole", name))).use { it.write(bytes) }
        return address(how, name)
    }

    private fun address(
        how: String,
        name: String,
    ): Uri = "content://${test.context.packageName}.others/$how/$name".toUri()

    private companion object {
        const val HANDED = "handed"
    }
}

/** This picture as a file of the kind [format]. */
internal fun Bitmap.asFile(format: Bitmap.CompressFormat = Bitmap.CompressFormat.JPEG): ByteArray =
    ByteArrayOutputStream().also { compress(format, 95, it) }.toByteArray()
