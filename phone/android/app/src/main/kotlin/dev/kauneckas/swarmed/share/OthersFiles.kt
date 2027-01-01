package dev.kauneckas.swarmed.share

import android.content.ContentResolver
import android.content.Context
import android.content.res.AssetFileDescriptor
import android.net.Uri
import android.os.CancellationSignal
import android.os.Process
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import android.system.StructStat
import java.io.FileDescriptor
import java.io.InputStream

/**
 * Whether [address] is one of another app's, which gives the app what is there or does not. Any
 * other could be a file of this app's own, such as what it keeps of a host.
 */
internal fun Context.isOthers(address: Uri): Boolean {
    // As Android reads it to find who gives it: what is before the last @ names a user of the
    // phone, in whatever way it is written.
    val authority = address.authority.orEmpty().substringAfterLast('@')
    val gives = packageManager.resolveContentProvider(authority, 0)
    return address.scheme == ContentResolver.SCHEME_CONTENT &&
        authority.isNotEmpty() && gives?.packageName != packageName
}

/**
 * Opens what another app shares, by an address that this app was given. **Neither is trusted:** any app can
 * share, with whatever address it likes, and the app behind that answers as it likes.
 *
 * - **The address is another app's** ([isOthers]). A `file:` address is refused, and so is one of this app.
 * - **What is opened is looked at itself,** and not the address a second time: it has to be a file or what
 *   another app writes into, and must not belong to this app. All files of this app do, so no link and no
 *   other spelling leads to one of them.
 * - **That other app may end at any time.** Android would end this one too if it held on to it in the usual
 *   way, so it does not.
 */
internal class OthersFiles(
    private val app: Context,
    /** What Android says of something that is open. */
    private val looks: (FileDescriptor) -> StructStat = Os::fstat,
) {
    /**
     * What is at this [address], or null if it is refused. It waits for the other app, until [stop] says
     * that nobody wants it any more.
     */
    fun open(
        address: Uri,
        stop: CancellationSignal,
    ): InputStream? {
        val given = (if (app.isOthers(address)) given(address, stop) else null) ?: return null
        var stream: InputStream? = null
        try {
            if (isOthers(given.fileDescriptor)) stream = given.createInputStream()
        } finally {
            if (stream == null) given.close()
        }
        return stream
    }

    private fun given(
        address: Uri,
        stop: CancellationSignal,
    ): AssetFileDescriptor? =
        app.contentResolver
            .acquireUnstableContentProviderClient(address)
            ?.use { it.openTypedAssetFileDescriptor(address, ANYTHING, null, stop) }

    private fun isOthers(open: FileDescriptor): Boolean =
        try {
            val its = looks(open)
            canBeRead(its.st_mode) && its.st_uid != Process.myUid()
        } catch (_: ErrnoException) {
            false
        }

    private fun canBeRead(kind: Int) =
        OsConstants.S_ISREG(kind) || OsConstants.S_ISFIFO(kind) || OsConstants.S_ISSOCK(kind)

    private companion object {
        /** As Android asks where only a file is wanted. The other app may say of it what it likes. */
        const val ANYTHING = "*/*"
    }
}
