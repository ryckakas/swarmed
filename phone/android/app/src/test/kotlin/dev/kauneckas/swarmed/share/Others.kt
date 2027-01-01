package dev.kauneckas.swarmed.share

import android.content.ContentProvider
import android.content.ContentValues
import android.content.pm.ProviderInfo
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.system.OsConstants
import android.system.StructStat
import androidx.core.net.toUri
import org.robolectric.Robolectric
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import java.io.File

/** Another app on the phone that shares something, and answers for it as a test says. */
internal class Others(
    /** Where it has its files. */
    private val folder: File,
) {
    private val answers = mutableMapOf<String, () -> ParcelFileDescriptor?>()

    /** The addresses that it was asked for, in order. */
    val asked = mutableListOf<Uri>()

    init {
        val app = RuntimeEnvironment.getApplication()
        val its = ProviderInfo().apply { packageName = "dev.other" }
        its.authority = AUTHORITY
        its.name = Provider::class.java.name
        shadowOf(app.packageManager).addOrUpdateProvider(its)
        val provider = Robolectric.buildContentProvider(Provider::class.java).create(AUTHORITY)
        provider.get().others = this
    }

    /** Shares what [answer] gives, by an address that has this [name]. */
    fun shares(
        name: String,
        answer: () -> ParcelFileDescriptor?,
    ): Uri {
        answers["/$name"] = answer
        return "content://$AUTHORITY/$name".toUri()
    }

    fun shares(
        name: String,
        bytes: ByteArray,
    ): Uri = shares(name) { file(name, bytes) }

    fun file(
        name: String,
        bytes: ByteArray,
    ): ParcelFileDescriptor {
        val file = File(folder, name).apply { writeBytes(bytes) }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    private fun opens(address: Uri): ParcelFileDescriptor? {
        asked += address
        return answers.getValue(address.path.orEmpty())()
    }

    class Provider : ContentProvider() {
        internal lateinit var others: Others

        override fun onCreate() = true

        override fun openFile(
            uri: Uri,
            mode: String,
        ): ParcelFileDescriptor? = others.opens(uri)

        override fun getType(uri: Uri) = "image/jpeg"

        override fun query(
            uri: Uri,
            projection: Array<out String>?,
            selection: String?,
            selectionArgs: Array<out String>?,
            sortOrder: String?,
        ): Cursor? = null

        override fun insert(
            uri: Uri,
            values: ContentValues?,
        ): Uri? = null

        override fun delete(
            uri: Uri,
            selection: String?,
            selectionArgs: Array<out String>?,
        ) = 0

        override fun update(
            uri: Uri,
            values: ContentValues?,
            selection: String?,
            selectionArgs: Array<out String>?,
        ) = 0
    }

    companion object {
        const val AUTHORITY = "dev.other.photos"

        /** What Android says of something that is open, of this [kind] and of the user id [owner]. */
        fun open(
            kind: Int = OsConstants.S_IFREG,
            owner: Int = 10_321,
        ) = StructStat(0, 0, kind, 1, owner, 0, 0, 0, 0, 0, 0, 0, 0)
    }
}
