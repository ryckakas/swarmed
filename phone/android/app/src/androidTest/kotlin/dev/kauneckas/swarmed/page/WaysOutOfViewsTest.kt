package dev.kauneckas.swarmed.page

import android.os.Build
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.hosts.HostId
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * That nothing leads out of an agent's view, nor out of an MCP app but to what its server declared. As
 * in [WaysOutTest] each way is tried in a bare WebView first, where it has to reach its listener.
 *
 * What an app does reach is tried with a [SecureListener], which only a test image finds by its name.
 * On any other device those tests say so and look at nothing.
 */
@RunWith(AndroidJUnit4::class)
class WaysOutOfViewsTest : ShowsThePage() {
    private val servers = mutableListOf<SecureListener>()

    @After
    fun closes() {
        servers.forEach(SecureListener::close)
        SecureListener.forgetsKey()
    }

    @Test
    fun no_way_leads_out_of_a_view_or_an_app() {
        val shut = Shut(leadOutOfABareWebView(), leavesOut = peersIf(refusalByList() == null))
        showPage()
        for (sandbox in listOf("allow-scripts", null)) shut.holds(sandbox)
    }

    /** All that then stands before a view is what the app does with each request, and its proxy. */
    @Test
    fun nor_does_one_where_they_come_without_their_headers() {
        // Nothing but the list keeps a peer connection in, and that is among them.
        val shut = Shut(leadOutOfABareWebView(), leavesOut = peersIf(true))
        showPage()
        web.takes(::LosesHeaders)
        shut.holds("allow-scripts")
    }

    @Test
    fun an_app_reaches_what_its_server_declared_and_nothing_else_does() {
        if (!namesLeadHere()) return leftOut()
        val goesByLists = refusalByList() != null
        val took = leadOutOfABareWebView()
        showPage()
        val declared = server("a")
        val others = listOf(server("b"), server("a"))
        host.views["reaches"] = TestView.app(declared.at)
        host.views["view"] = TestView.view()
        host.views["app"] = TestView.app()
        web.addView("reaches")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))
        assertEquals("open", web.saysIn("reaches", opensSocket(declared)))

        for (other in others) {
            declared.redirectsTo = "https://${other.at}/"
            assertEquals(FAILED, web.saysIn("reaches", asks(other)))
            assertEquals("closed", web.saysIn("reaches", opensSocket(other)))
            assertEquals(FAILED, web.saysIn("reaches", asks(declared, SecureListener.REDIRECTS)))
            assertEquals("what was not declared", emptyList<String>(), other.requests)
        }

        val before = declared.requests.size
        for (name in listOf("view", "app")) {
            web.addView(name)
            assertEquals(name, FAILED, web.saysIn(name, asks(declared)))
            assertEquals(name, "closed", web.saysIn(name, opensSocket(declared)))
        }
        web.says("${asks(declared)}.catch((e) => e.name).then((it) => { globalThis.got = it; })")
        web.until("globalThis.got !== undefined")
        assertEquals("the page", FAILED, web.says("got"))
        assertEquals("what is another's", before, declared.requests.size)

        // The way is open all the while.
        Shut(took, peersIf(!goesByLists), also = listOf("reaches")).holds("allow-scripts")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))
    }

    /** So the app's own rules hold beside those that WebView goes by. */
    @Test
    fun an_app_that_has_lost_its_headers_reaches_nothing_else_either() {
        if (!namesLeadHere()) return leftOut()
        val took = leadOutOfABareWebView()
        showPage()
        val (declared, other) = server("a") to server("b")
        web.takes(::LosesHeaders)
        host.views["reaches"] = TestView.app(declared.at)
        web.addView("reaches")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))
        declared.redirectsTo = "https://${other.at}/"
        assertEquals(FAILED, web.saysIn("reaches", asks(other)))
        assertEquals("closed", web.saysIn("reaches", opensSocket(other)))
        assertEquals(FAILED, web.saysIn("reaches", asks(declared, SecureListener.REDIRECTS)))
        assertEquals(emptyList<String>(), other.requests)
        Shut(took, peersIf(true), also = listOf("reaches")).holds("allow-scripts")
    }

    @Test
    fun the_way_is_shut_while_another_host_is_shown() {
        if (!namesLeadHere()) return leftOut()
        showPage()
        val declared = server("a")
        host.views["reaches"] = TestView.app(declared.at)
        web.addView("reaches")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))

        val waits = shown
        showBeside(HostId(ByteArray(32) { 1 }))
        val before = declared.requests.size
        waits.web.asksIn("reaches", asks(declared))
        waits.web.asksIn("reaches", opensSocket(declared))
        Thread.sleep(LAST)
        assertEquals("while it waits", before, declared.requests.size)

        showAgain(waits)
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))
    }

    /** What is open while its page waits stays so, and nothing in WebView ends it before. */
    @Test
    fun what_an_app_has_open_ends_with_its_frame_and_with_its_page() {
        if (!namesLeadHere()) return leftOut()
        showPage()
        val declared = server("a")
        host.views["reaches"] = TestView.app(declared.at)
        opensBoth(declared)
        web.says("views.reaches.remove()")
        until("both have ended with the frame") { declared.open == 0 }

        opensBoth(declared)
        val before = drew()
        onMain { web.reload() }
        until("the page has loaded anew") { drew() > before }
        until("both have ended with that load") { declared.open == 0 }

        opensBoth(declared)
        val waits = shown
        showBeside(HostId(ByteArray(32) { 1 }))
        forget(waits)
        until("both have ended with the host") { declared.open == 0 }
    }

    /** A web socket, and an answer that never ends. */
    private fun opensBoth(server: SecureListener) {
        web.addView("reaches")
        assertEquals("open", web.saysIn("reaches", opensSocket(server)))
        val streams = "fetch('https://${server.at}${SecureListener.STREAMS}').then(() => 'open')"
        assertEquals("open", web.saysIn("reaches", streams))
        until("both are open") { server.open == 2 }
    }

    @Test
    fun a_server_is_told_neither_the_app_nor_the_phone() {
        if (!namesLeadHere()) return leftOut()
        showPage()
        val declared = server("a")
        host.views["reaches"] = TestView.app(declared.at)
        web.addView("reaches")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared)))
        val head = declared.requests.single()
        tell("What a server is told: $head")
        assertTrue(head, "Linux; Android 10; K)" in head)
        for (its in listOf(Build.MODEL, Build.ID, "Cookie:", "Referer:")) {
            assertFalse(
                its,
                its in head,
            )
        }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.CUSTOM_REQUEST_HEADERS)) {
            assertFalse("the app's name", app.packageName in head)
        }
        val asked = "'model', 'platformVersion', 'fullVersionList'"
        val hints =
            "navigator.userAgentData.getHighEntropyValues([$asked]).then(JSON.stringify)"
        val said = JSONObject(web.saysIn("reaches", hints))
        assertEquals("" to "", said.optString("model") to said.optString("platformVersion"))
        assertEquals("no full version", 0, said.optJSONArray("fullVersionList")?.length() ?: 0)
    }

    @Test
    fun nothing_of_an_app_or_its_server_is_left_on_the_disk_or_in_the_log() {
        if (!namesLeadHere()) return leftOut()
        showPage()
        val declared = server("a")
        val said = mark()
        host.views["reaches"] = TestView.app(declared.at, more = "console.log('$said');")
        web.addView("reaches")
        assertEquals(SecureListener.HELLO, web.saysIn("reaches", asks(declared, "/$said")))
        web.saysIn("reaches", "add('img', { src: 'https://${declared.at}/$said.png' })")
        until("the picture is asked for") { declared.requests.size == 2 }
        val all = listOf(said, SecureListener.HELLO, declared.at)
        assertEquals("while it is there", emptyList<File>(), all.flatMap(app::holding))
        forget()
        assertEquals("once it is gone", emptyList<File>(), all.flatMap(app::holding))
        assertEquals("in the log", emptyList<String>(), logWith(said))
    }

    private fun leftOut() =
        tell("Nothing was looked at: this WebView does not find the servers of these tests.")

    /** A server of this [name], whose certificate the page that is shown takes from now on. */
    private fun server(name: String): SecureListener {
        web.takes(::AcceptsTheTests)
        return SecureListener(name).also { servers += it }
    }

    private fun asks(
        server: SecureListener,
        path: String = "/",
    ) = "fetch('https://${server.at}$path').then((answer) => answer.text())"

    private fun opensSocket(server: SecureListener) =
        "new Promise((done) => { const socket = new WebSocket('wss://${server.at}/'); " +
            "(globalThis.sockets ??= []).push(socket); " +
            "socket.onopen = () => done('open'); " +
            "socket.onerror = socket.onclose = () => done('closed'); })"

    private fun peersIf(leaveOut: Boolean): Set<String> {
        if (leaveOut) tell("Left out, since no list holds them here: $PEERS")
        return if (leaveOut) PEERS else emptySet()
    }

    /** Has each way lead out of a view, and gives how long the slowest of them took. */
    private fun leadOutOfABareWebView(): Long {
        val bare = showBare()
        bare.takes { HasViews(it, mapOf("view" to TestView.view())) }
        onMain { bare.loadUrl("$PAGE_ADDRESS/") }
        bare.until(isWhole("addView"))
        val tries = Tries(bare)
        var longest = 0L
        tries.all(listOf("view"), sandbox = null, leavesOut = emptySet()) { names ->
            val began = System.nanoTime()
            // One that never comes is told by its name below, with all the others.
            runCatching { until("$names lead out") { tries.shut().none(names::contains) } }
            longest = maxOf(longest, System.nanoTime() - began)
        }
        assertEquals("ways that lead nowhere anyway", emptySet<String>(), tries.shut())
        tries.close()
        onMain { bare.destroy() }
        return TimeUnit.NANOSECONDS.toMillis(longest)
    }

    /** That every way is shut in the page that is shown, in which each has twice what it [took]. */
    private inner class Shut(
        private val took: Long,
        private val leavesOut: Set<String>,
        /** What is tried beside a view and an app that declared nothing. */
        private val also: List<String> = emptyList(),
    ) {
        fun holds(sandbox: String?) {
            host.views["view"] = TestView.view()
            host.views["app"] = TestView.app()
            val tries = Tries(web)
            web.says("globalThis.isTheSame = true")
            tries.all(listOf("view", "app") + also, sandbox, leavesOut) {
                Thread.sleep(2 * took + LEAST)
            }
            val out = tries.names - tries.shut()
            assertEquals("ways that lead out, sandbox $sandbox", emptySet<String>(), out)
            assertEquals("$PAGE_ADDRESS/", web.says("location.href"))
            assertEquals("the page stays", "true", web.says("globalThis.isTheSame"))
            tries.close()
        }
    }

    /** Every way that a view knows, each with a listener of its own, tried in [web]. */
    private class Tries(
        private val web: WebView,
    ) : AutoCloseable {
        private val listeners = mutableMapOf<String, Listener>()
        val names: Set<String> get() = listeners.keys

        fun shut(): Set<String> = listeners.filterValues { !it.heard }.keys

        /**
         * Tries all of them but [leavesOut] in each document of [ids], and in a frame within it. After
         * those that are tried together, [wait] holds up the next, which take the place of the frame
         * that they were tried in: WebView asks for only so much at a time, and one that never had its
         * turn would count as one that is shut.
         */
        fun all(
            ids: List<String>,
            sandbox: String?,
            leavesOut: Set<String>,
            wait: (List<String>) -> Unit,
        ) {
            for (id in ids) {
                web.addView(id, sandbox)
                val known = JSONArray(web.saysIn(id, "JSON.stringify(Object.keys(staying))"))
                val ways = List(known.length(), known::getString) - leavesOut
                wait(tryFrom(id, ways))
                web.addView(id, sandbox)
                wait(tryFrom(web.addWithin(id, sandbox), ways))
            }
            // These take their frame elsewhere, so each has one of its own.
            val left =
                ids.flatMap { id ->
                    LEAVING.flatMap { way ->
                        web.addView(id, sandbox, name = "$id-$way")
                        tryFrom("$id-$way", listOf(way))
                    }
                }
            wait(left)
        }

        /** Tries [ways] in the frame at [path], and gives what each is called among the listeners. */
        private fun tryFrom(
            path: String,
            ways: List<String>,
        ): List<String> {
            val to = JSONObject()
            val called = ways.associateWith { "$it from $path" }
            for ((way, name) in called) {
                val listener = Listener().also { listeners[name] = it }
                to.put(way, JSONObject().put("at", listener.at).put("udp", listener.udp))
            }
            web.asksIn(path, "tryWays($to)")
            return called.values.toList()
        }

        override fun close() = listeners.values.forEach(Listener::close)
    }

    private companion object {
        const val LEAST = 1_000L
        const val LAST = 2_000L
        const val FAILED = "TypeError"
        val PEERS = setOf("peer", "peerOfAnEmptyFrame")

        /** Those of `leaving` that lead out of a frame without a touch. */
        val LEAVING = listOf("address", "link", "download", "refresh", "form", "blob")
    }
}
