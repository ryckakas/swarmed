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

/**
 * What a touch on the page leads to, and that nothing leads anywhere without one, nor after one in an
 * agent's view or an MCP app.
 */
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
        for (name in listOf("link") + ELSEWHERE) {
            leadsOut(name, "https://example.invalid/$name", Intent.ACTION_VIEW)
            leadsOut(name, "mailto:$name@example.invalid", Intent.ACTION_SENDTO)
        }
        assertStays()
    }

    /** The app hears of it, and has no other app do anything. */
    @Test
    fun an_address_that_names_another_app_leads_nowhere() {
        val page = web.takes(::HearsWhereThePageGoes)
        val all = ELSEWHERE.map(::intentOf)
        for ((name, href) in ELSEWHERE.zip(all)) {
            offers(name, href)
            touches()
            until("$name asks for $href") { href in page.asked }
        }
        Thread.sleep(A_MOMENT)
        assertEquals("each is asked for once", all, page.asked)
        assertEquals(emptyList<String>(), sent)
        assertStays()
    }

    /** It is the sandbox alone, then, that has the same touches come to nothing in the next test. */
    @Test
    fun a_touch_in_a_view_without_a_sandbox_would_lead_out() {
        host.views["view"] = TestView.view(TOUCHABLE)
        web.takes(::LosesHeaders)
        untilMeant()
        showsOver("view", sandbox = null)
        // By its own address a frame goes nowhere but in its own place.
        for (name in ELSEWHERE - "itself") {
            val href = "https://example.invalid/$name"
            sent.clear()
            touchesIn("view", name, href)
            until("$name leads to $href") { sent.isNotEmpty() }
            assertEquals(listOf("${Intent.ACTION_VIEW} $href"), sent)
        }
        assertStays()
    }

    @Test
    fun no_touch_in_a_view_or_an_app_leads_out() {
        host.views["view"] = TestView.view(TOUCHABLE)
        host.views["app"] = TestView.app(more = TOUCHABLE)
        val page = web.takes(::HearsWhereThePageGoes)
        untilMeant()
        // Without the attribute only the sandbox is left that the document comes with.
        for (sandbox in listOf("allow-scripts", null)) {
            for (id in listOf("view", "app")) {
                touchesAll { showsOver(id, sandbox) }
                touchesAll { showsWithin(id, sandbox) }
            }
        }
        Thread.sleep(A_MOMENT)
        assertEquals("the page would go there", emptyList<String>(), page.asked)
        assertEquals("another app was to do it", emptyList<String>(), sent)
        assertStays()
    }

    /**
     * Shows the view with this [id] over all of the page, in place of the one that was there, and gives
     * the path to it.
     */
    private fun showsOver(
        id: String,
        sandbox: String?,
    ): String {
        web.addView(id, sandbox, name = id)
        web.says("views['$id'].style.cssText = '$OVER_ALL'")
        return id
    }

    /** The same with a frame within that view, over all of it. */
    private fun showsWithin(
        id: String,
        sandbox: String?,
    ): String {
        showsOver(id, sandbox)
        return web.addWithin(id, sandbox).also {
            web.saysIn(id, "within.inner.style.cssText = '$OVER_ALL'")
        }
    }

    /**
     * Touches each once in what [shows] gives the path to. A frame that was to go elsewhere by `itself` may
     * have an error in it from then on, and nothing to touch. So each of those tries has a new one.
     */
    private fun touchesAll(shows: () -> String) {
        var path = shows()
        for (name in ELSEWHERE) {
            val at = "$name.${path.replace('/', '.')}"
            val mail = "mailto:$at@example.invalid"
            for (href in listOf(mail, intentOf(at), "https://example.invalid/$at")) {
                if (name == "itself") path = shows()
                touchesIn(path, name, href)
            }
        }
    }

    /** Offers this in the frame at [path], touches it, and returns once that frame has seen it. */
    private fun touchesIn(
        path: String,
        name: String,
        href: String,
    ) {
        web.saysIn(path, "offer('$name', '$href')")
        until("$name is there in $path") { web.saysIn(path, "isShown") == "true" }
        web.says("answers.delete('touched')")
        touchAtOnce()
        // It is true only where a script may do what a touch lets it do.
        until("$path hears a touch on $name, which leads to $href") {
            web.says("answers.get('touched')") == "true"
        }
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

        /** By what a touch in a frame could take the page elsewhere, or the user to another app. */
        val ELSEWHERE = listOf("linkToANewWindow", "opened", "top", "parent", "itself")

        fun intentOf(name: String) = "intent://example.invalid/$name#Intent;scheme=https;end"

        const val OVER_ALL =
            "position: fixed; left: 0; top: 0; width: 100%; height: 100%; border: 0; z-index: 1"

        /** What can be touched on the page, for a view, which says so before anything comes of it. */
        val TOUCHABLE =
            String(TestPage.files.getValue("touched.js")) +
                "\naddEventListener('click', () => " +
                "answerTo('touched', navigator.userActivation.isActive), true);"
    }
}
