package dev.kauneckas.swarmed.page

import android.app.Instrumentation
import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.util.Collections

/** What a touch on the page leads to, and that nothing leads anywhere without one. */
@RunWith(AndroidJUnit4::class)
class LinksOnAndroidTest : ShowsThePage() {
    /** What the app has other apps do, in order. None of them hears of it. */
    private val sent = Collections.synchronizedList(mutableListOf<String>())
    private val monitor =
        object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult {
                sent += "${intent.action} ${intent.dataString}"
                return Instrumentation.ActivityResult(0, null)
            }
        }

    @Before
    fun shows() {
        showPage()
        instrumentation.addMonitor(monitor)
    }

    @After
    fun hearsNoMore() = instrumentation.removeMonitor(monitor)

    private fun offers(
        name: String,
        href: String = "",
    ) {
        web.says("offer('$name', '$href')")
        web.until("isShown")
    }

    /** Touches what the page offers now, and returns once the page has seen it. */
    private fun touches() {
        val before = web.says("clicks")
        touch()
        web.until("clicks > $before")
    }

    @Test
    fun a_link_leads_out_after_a_touch_and_not_without_one() {
        for (name in listOf("link", "linkToANewWindow", "opened")) {
            leadsOut(name, "https://example.invalid/$name", Intent.ACTION_VIEW)
            leadsOut(name, "mailto:$name@example.invalid", Intent.ACTION_SENDTO)
        }
        assertStays()
    }

    private fun leadsOut(
        name: String,
        href: String,
        action: String,
    ) {
        sent.clear()
        offers(name, href)
        web.says("document.getElementById('place').firstChild.click()")
        Thread.sleep(A_MOMENT)
        assertEquals("without a touch", emptyList<String>(), sent)

        touches()
        until("$name leads to $href") { sent.isNotEmpty() }
        assertEquals(listOf("$action $href"), sent)
    }

    @Test
    fun a_download_leads_nowhere() {
        for (name in listOf("download", "downloadOfABlob")) {
            offers(name, "/page.js")
            touches()
        }
        Thread.sleep(A_MOMENT)
        assertEquals(emptyList<String>(), sent)
        assertStays()
    }

    @Test
    fun the_phone_gives_the_page_no_file_no_microphone_and_no_place() {
        val names = listOf("file", "microphone", "place")
        for (name in names) {
            offers(name)
            val before = web.says("seen.length")
            touches()
            web.until("seen.length > $before")
        }
        assertEquals(names.joinToString(",") { "no $it" }, web.says("seen"))
        assertEquals("nobody was asked for one", emptyList<String>(), sent)
        assertStays()
    }

    /** It is the same page as before, and it still speaks with the app. */
    private fun assertStays() {
        assertEquals(1, loads.begun.value)
        web.says("show('still_there')")
        web.until("answer !== null")
        assertEquals(listOf("still_there"), host.commands)
    }

    private companion object {
        /** Longer than a link takes that leads somewhere. */
        const val A_MOMENT = 500L
    }
}
