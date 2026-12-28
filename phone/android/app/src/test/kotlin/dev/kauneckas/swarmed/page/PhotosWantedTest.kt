package dev.kauneckas.swarmed.page

import android.webkit.WebChromeClient.FileChooserParams.MODE_OPEN
import android.webkit.WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE
import android.webkit.WebChromeClient.FileChooserParams.MODE_SAVE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What a page may have of the phone's photos, and that it gets nothing else. */
class PhotosWantedTest {
    private val modes = listOf(MODE_OPEN, MODE_OPEN_MULTIPLE, FOLDER, MODE_SAVE, -1, 99)

    @Test
    fun `a page may want one photo, several, or one from the camera`() {
        assertEquals(PhotosWanted.One, photosWanted(MODE_OPEN, PHOTOS, takesOne = false))
        assertEquals(
            PhotosWanted.Several,
            photosWanted(MODE_OPEN_MULTIPLE, PHOTOS, takesOne = false),
        )
        assertEquals(PhotosWanted.Taken, photosWanted(MODE_OPEN, PHOTOS, takesOne = true))
        val twice = PHOTOS + PHOTOS
        assertEquals(PhotosWanted.One, photosWanted(MODE_OPEN, twice, takesOne = false))
    }

    @Test
    fun `the camera takes one, never several`() {
        assertNull(photosWanted(MODE_OPEN_MULTIPLE, PHOTOS, takesOne = true))
    }

    @Test
    fun `no folder, no place to save something, and nothing that is not known`() {
        for (mode in modes - MODE_OPEN - MODE_OPEN_MULTIPLE) {
            for (takesOne in listOf(true, false)) {
                assertNull("$mode", photosWanted(mode, PHOTOS, takesOne))
            }
        }
    }

    @Test
    fun `nothing but photos, by that one word for them`() {
        val others =
            listOf(
                emptyList(),
                listOf(""),
                listOf("*/*"),
                listOf("image/png"),
                listOf("image/*", "video/*"),
                listOf("image/*", ""),
                listOf(".jpg"),
                listOf("IMAGE/*"),
                listOf(" image/*"),
                listOf("image/*,application/pdf"),
                listOf("image/*;a=b"),
            )
        for (accepts in others) {
            for (mode in modes) {
                for (takesOne in listOf(true, false)) {
                    assertNull("$accepts in $mode", photosWanted(mode, accepts, takesOne))
                }
            }
        }
    }

    private companion object {
        val PHOTOS = listOf("image/*")

        /** `MODE_OPEN_FOLDER`, a name that only newer versions of Android have. */
        const val FOLDER = 2
    }
}
