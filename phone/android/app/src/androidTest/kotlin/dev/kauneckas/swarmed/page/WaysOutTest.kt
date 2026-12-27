package dev.kauneckas.swarmed.page

import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.TimeUnit

/**
 * That none of the ways in `ways.js` leads out of the app: not from the page, from a frame of its own
 * address or from a worker. Every way is tried against an address without a name, on the phone itself.
 *
 * Each is tried in a bare WebView first, where it has to reach its listener. So a try that this
 * phone's WebView would not even make does not count as one that is shut.
 */
@RunWith(AndroidJUnit4::class)
class WaysOutTest : ShowsThePage() {
    @Test
    fun each_way_that_leads_out_of_a_bare_webview_is_shut_in_the_app() {
        val took = leadOutOfABareWebView()
        showPage()
        val refusals = assertShut(web, took)
        assertFalse("a document without the app's policy: $refusals", 0 in refusals)
    }

    /** What the app gives a page beside its files would else hide whether the rest holds. */
    @Test
    fun each_of_them_is_shut_as_well_where_the_files_come_without_the_app_s_headers() {
        val took = leadOutOfABareWebView()
        showPage()
        web.losesHeaders()
        val refusals = assertShut(web, took)
        assertEquals("the policies that refused something", listOf(0, 0), refusals)
    }

    /** WebView sends it by itself, as soon as the policy refuses something. */
    @Test
    fun a_report_that_the_host_s_policy_asks_for_is_shut_in_the_app() {
        val heard = Listener()
        val bare = Tries(showBare(reportingTo(heard)))
        bare.load()
        bare.web.breaksPolicy()
        until("the report leads out") { heard.heard }
        onMain { bare.web.destroy() }

        val unheard = Listener()
        showPage(files = TestPage.with(reportingTo(unheard)))
        web.breaksPolicy()
        Thread.sleep(LAST)
        assertFalse(unheard.heard)
    }

    private fun reportingTo(listener: Listener) =
        mapOf("Content-Security-Policy" to "img-src 'none'; report-uri https://${listener.at}/")

    private fun WebView.breaksPolicy() {
        says("add('img', { src: '/a.png' })")
        until("refusals === 1")
    }

    @Test
    fun the_page_does_not_make_way_for_a_blank_one() {
        val places = listOf("self", "ways.contentWindow")
        val bare = Tries(showBare())
        for (from in places) {
            bare.loadWithFrame()
            bare.web.says("$from.goBlank()")
            bare.web.until("location.href === 'about:blank'")
        }
        onMain { bare.web.destroy() }

        showPage()
        val tries = Tries(web)
        for (from in places) {
            tries.loadWithFrame()
            web.says("globalThis.isTheSame = true")
            web.says("$from.goBlank()")
            Thread.sleep(LAST)
            assertEquals(from, "$PAGE_ADDRESS/", web.says("location.href"))
            assertEquals(from, "true", web.says("globalThis.isTheSame"))
        }
    }

    /** Has each way lead out, and gives how long those took that are tried together. */
    private fun leadOutOfABareWebView(): Map<List<String>, Long> {
        val took = mutableMapOf<List<String>, Long>()
        val out = Tries(showBare())
        out.all { names ->
            val began = System.nanoTime()
            // One that never comes is told by its name below, with all the others.
            runCatching { until("$names lead out") { out.shut().none(names::contains) } }
            took[names] = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - began)
        }
        assertEquals("ways that lead nowhere anyway", emptySet<String>(), out.shut())
        onMain { out.web.destroy() }
        return took
    }

    /** Gives how much their policies refused of what the page tried, and of what the frame did. */
    private fun assertShut(
        web: WebView,
        took: Map<List<String>, Long>,
    ): List<Int> {
        val shut = Tries(web)
        // The next page ends what the last one tries, so each has more time than it needed to get out.
        shut.all { names -> Thread.sleep(2 * took.getValue(names) + LEAST) }
        Thread.sleep(LAST)
        assertEquals("ways that lead out of the app", emptySet<String>(), shut.names - shut.shut())
        return shut.refusals
    }

    /** From its next load on the page's files come without what the app adds. All its rules stay. */
    private fun WebView.losesHeaders() =
        onMain {
            val own = webViewClient
            webViewClient =
                object : WebViewClient() {
                    override fun shouldInterceptRequest(
                        view: WebView,
                        request: WebResourceRequest,
                    ) = own.shouldInterceptRequest(view, request)?.apply {
                        responseHeaders = responseHeaders - given(NOTHING).responseHeaders.keys
                    }

                    override fun shouldOverrideUrlLoading(
                        view: WebView,
                        request: WebResourceRequest,
                    ) = own.shouldOverrideUrlLoading(view, request)

                    override fun onRenderProcessGone(
                        view: WebView,
                        detail: RenderProcessGoneDetail,
                    ) = own.onRenderProcessGone(view, detail)
                }
        }

    /** Every way that the page knows, each with a listener of its own, tried in [web]. */
    private class Tries(
        val web: WebView,
    ) {
        private val listeners = mutableMapOf<String, Listener>()
        val names: Set<String> get() = listeners.keys

        /** How often a policy refused what stays: in the page, and in the frame. */
        var refusals = emptyList<Int>()
            private set

        fun shut(): Set<String> = listeners.filterValues { !it.heard }.keys

        /** Tries all of them. After those that one page can try, [wait] holds up the next page. */
        fun all(wait: (List<String>) -> Unit) {
            loadWithFrame()
            val places = listOf("self", "ways.contentWindow")
            val staying = names("staying")
            val tried = places.flatMap { from -> tryFrom(from, staying) }
            wait(tried)
            refusals = places.map { web.says("$it.eval('refusals')").toInt() }
            web.says("forgetServiceWorkers()")
            web.until("serviceWorkers === 0")
            for (name in names("leaving")) {
                load()
                wait(tryFrom("self", listOf(name)))
            }
        }

        fun loadWithFrame() {
            load()
            web.says("addFrameOfWays()")
            web.until("typeof ways.contentWindow.tryWays === 'function'")
        }

        /** Another page each time, since the last one may be gone. */
        fun load() {
            web.until("globalThis.isOld = true")
            onMain { web.loadUrl("$PAGE_ADDRESS/") }
            web.until("!globalThis.isOld && typeof tryWays === 'function'")
        }

        private fun names(of: String): List<String> {
            val names = JSONArray(web.says("JSON.stringify(Object.keys($of))"))
            return List(names.length(), names::getString)
        }

        /** Tries [ways] from the window [from], and gives what each is called among the listeners. */
        private fun tryFrom(
            from: String,
            ways: List<String>,
        ): List<String> {
            val to = JSONObject()
            val called = ways.associateWith { "$it from $from" }
            for ((way, name) in called) {
                val listener = Listener().also { listeners[name] = it }
                to.put(way, JSONObject().put("at", listener.at).put("udp", listener.udp))
            }
            web.says("$from.tryWays($to)")
            return called.values.toList()
        }
    }

    private companion object {
        const val LEAST = 500L
        const val LAST = 2_000L

        /** A file that the host sends no headers with. */
        val NOTHING get() = PageFile(200, emptyMap(), ByteArray(0).inputStream())
    }
}
