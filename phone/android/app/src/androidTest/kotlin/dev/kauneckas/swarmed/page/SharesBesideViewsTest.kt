package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.core.graphics.createBitmap
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.share.OthersOnAndroid
import dev.kauneckas.swarmed.share.Shares
import dev.kauneckas.swarmed.share.asFile
import org.json.JSONArray
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/**
 * That a shared image goes to the page and to nothing that the page has in its frames, though WebView does
 * not tell the app which of them asks.
 */
@RunWith(AndroidJUnit4::class)
class SharesBesideViewsTest : ShowsThePage() {
    private val others = OthersOnAndroid()

    @After
    fun leavesNothing() {
        val shares = app.shares
        onMain {
            shares.waiting.value.first
                ?.let { shares.drops(it.number) }
        }
        others.forgetsAll()
    }

    /**
     * They try without a word, and with the very ones that the page was given, which nobody tells them. An
     * image that any of them had asked the app for would not be there for the page any more.
     */
    @Test
    fun neither_a_view_nor_an_app_gets_a_shared_image_and_the_page_gets_each_once() {
        host.views["view"] = TestView.view()
        host.views["app"] = TestView.app()
        showPage()
        val images = sharedImages()
        assertEquals(2, images.size)
        for (name in listOf("view", "app")) {
            web.addView(name)
            for (address in images + SHARED + "${SHARED}1") {
                val found = finds("$PAGE_ADDRESS$address").map { web.saysIn(name, it) }
                assertEquals("$name, $address", emptyList<String>(), found.filter { it == "came" })
                // What a frame shows cannot be told from in here, only that nobody was asked for it.
                web.saysIn(name, "add('iframe', { src: '$PAGE_ADDRESS$address' }) && 'tried'")
            }
        }
        Thread.sleep(A_MOMENT)
        for (address in images) assertEquals("200 image/jpeg", web.gets(address))
        for (address in images) assertEquals("403 text/plain", web.gets(address))
    }

    /** What another app shares, once the page was given it: where each of the images is. */
    private fun sharedImages(): List<String> {
        val picture = createBitmap(60, 40).asFile()
        val addresses = List(2) { others.whole(picture) }
        onMain { app.shares.comes(Shares.Came("text", addresses)) }
        val number = web.hears("share", "share")
        web.says("say({ type: 'share-take', share: $number })")
        val images = JSONArray(web.hears("share-content", "images"))
        return List(images.length(), images::getString)
    }

    /** What the app said in this [field] of a message of this [type]. */
    private fun WebView.hears(
        type: String,
        field: String,
    ): String {
        until("told.some((one) => one.type === '$type')")
        return says("JSON.stringify(told.find((one) => one.type === '$type').$field)")
    }

    private fun WebView.gets(address: String): String {
        says("answer = null")
        val kind = "came.headers.get('Content-Type')"
        says("fetch('$address').then((came) => { answer = came.status + ' ' + $kind; })")
        until("answer !== null")
        return says("answer")
    }

    private companion object {
        const val A_MOMENT = 500L

        /** How a document would come to what is at this [address]. */
        fun finds(address: String): List<String> =
            listOf("fetch('$address', { mode: 'no-cors' }).then(() => 'came')") +
                listOf("img", "script").map { tag ->
                    "new Promise((done) => add('$tag', { src: '$address', " +
                        "onload: () => done('came'), onerror: () => done('refused') }))"
                }
    }
}
