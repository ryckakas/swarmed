package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * That a page reaches nothing but the app, whatever it tries.
 *
 * Each way out is tried twice: in a bare WebView, where it has to reach its listener, and in the app.
 * So a try that this phone's WebView would not even make does not count as one that is shut.
 */
@RunWith(AndroidJUnit4::class)
class WaysOutTest : ShowsThePage() {
    @Test
    fun each_way_that_leads_out_of_a_bare_webview_is_shut_in_the_app() {
        val took = mutableMapOf<List<String>, Long>()
        val out = Tries(openNetwork())
        out.all { names ->
            val began = System.nanoTime()
            // One that never comes is told by its name below, with all the others.
            runCatching { until("$names lead out") { out.shut().none(names::contains) } }
            took[names] = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - began)
        }
        assertEquals("ways that lead nowhere anyway", emptySet<String>(), out.shut())
        onMain { out.web.destroy() }

        showPage()
        val shut = Tries(web)
        // The next page ends what the last one tries, so each has more time than it needed to get out.
        shut.all { names -> Thread.sleep(2 * took.getValue(names) + LEAST) }
        Thread.sleep(LAST)
        assertEquals("ways that lead out of the app", emptySet<String>(), shut.names - shut.shut())
    }

    /** A bare WebView on the screen, with nothing left of what the app sets for all of them. */
    private fun openNetwork(): WebView {
        val lifted = CountDownLatch(1)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            onMain {
                ProxyController.getInstance().clearProxyOverride(Runnable::run, lifted::countDown)
            }
        }
        check(lifted.await(LONGEST, TimeUnit.SECONDS)) { "the proxy stays" }
        lateinit var web: WebView
        rule.scenario.onActivity {
            web = bareWebView(it)
            it.setContentView(web)
        }
        return web
    }

    /** Every way that the page knows, each with a listener of its own, tried in [web]. */
    private class Tries(
        val web: WebView,
    ) {
        private val listeners = mutableMapOf<String, Listener>()
        val names: Set<String> get() = listeners.keys

        fun shut(): Set<String> = listeners.filterValues { !it.heard }.keys

        /** Tries all of them. After those that one page can try, [wait] holds up the next page. */
        fun all(wait: (List<String>) -> Unit) {
            load()
            web.says("addFrameOfWays()")
            web.until("typeof ways.contentWindow.tryWays === 'function'")
            val staying = names("staying")
            web.says("ways.contentWindow.tryWays(${to(staying)})")
            wait(staying)
            web.says("forgetServiceWorkers()")
            web.until("serviceWorkers === 0")
            for (name in names("leaving")) {
                load()
                web.says("tryWays(${to(listOf(name))})")
                wait(listOf(name))
            }
        }

        /** Another page each time, since the last one may be gone. */
        private fun load() {
            web.until("globalThis.isOld = true")
            onMain { web.loadUrl("$PAGE_ADDRESS/") }
            web.until("!globalThis.isOld && typeof tryWays === 'function'")
        }

        private fun names(of: String): List<String> {
            val names = JSONArray(web.says("JSON.stringify(Object.keys($of))"))
            return List(names.length(), names::getString)
        }

        private fun to(names: List<String>): JSONObject {
            val to = JSONObject()
            for (name in names) {
                val listener = Listener().also { listeners[name] = it }
                to.put(name, JSONObject().put("at", listener.at).put("udp", listener.udp))
            }
            return to
        }
    }

    private companion object {
        const val LEAST = 500L
        const val LAST = 2_000L
        const val LONGEST = 10L
    }
}
