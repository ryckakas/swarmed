package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.hosts.HostId
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import kotlin.concurrent.thread

/**
 * That nothing stays in WebView's cache for a host's profile, where it puts what an MCP app was sent.
 *
 * The servers of the tests cannot show that by an app: WebView keeps nothing that came with a
 * certificate which nobody signed. So another WebView of the same profile loads something by `http:`,
 * which it does keep. For that the test build has one name that no server can have, [NAME]: see
 * `src/debug/res/xml/network_security.xml`.
 */
@RunWith(AndroidJUnit4::class)
class EmptiedCacheTest : ShowsThePage() {
    @Test
    fun what_webview_kept_is_gone_once_the_page_is_closed() {
        if (!namesLeadHere()) return leftOut()
        showPage()
        val kept = keepsSomething(profile())
        forget()
        until("nothing is left of it") { app.holding(kept).isEmpty() }
    }

    /** As after Android has ended the app, which closes no page. */
    @Test
    fun what_webview_kept_for_a_page_that_never_closed_is_gone_with_the_next_one() {
        if (!namesLeadHere()) return leftOut()
        val id = HostId(ByteArray(32))
        val kept = keepsSomething(PageFiles.nameOf(id))
        showPage(id)
        until("nothing is left of it") { app.holding(kept).isEmpty() }
    }

    private fun leftOut() =
        tell("Nothing was looked at: this WebView does not find the servers of these tests.")

    /** Has WebView keep something in this [profile], and gives a word that is in it. */
    private fun keepsSomething(profile: String): String {
        val word = mark()
        openNetwork()
        Tells(word).use { server ->
            val beside = onMain { WebView(app).apply { isIn(profile) } }
            onMain { beside.loadUrl("http://${server.at}/") }
            until("WebView has kept it") { app.holding(word).isNotEmpty() }
            onMain { beside.destroy() }
        }
        Thread.sleep(A_WHILE)
        assertNotEquals("it goes by itself", emptyList<File>(), app.holding(word))
        return word
    }

    private fun WebView.isIn(profile: String) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            ProfileStore.getInstance().getOrCreateProfile(profile)
            WebViewCompat.setProfile(this, profile)
        } else {
            error("this WebView has no profiles")
        }
    }

    /** A server on the device itself that answers [word] to whoever asks, and has them keep it. */
    private class Tells(
        private val word: String,
    ) : AutoCloseable {
        private val socket = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
        val at = "$NAME:${socket.localPort}"

        init {
            thread(isDaemon = true) {
                // It ends as the socket is closed.
                runCatching { while (true) socket.accept().use { runCatching { answers(it) } } }
            }
        }

        private fun answers(one: Socket) {
            val asked = one.getInputStream().bufferedReader()
            generateSequence(asked::readLine).first(String::isEmpty)
            val answer =
                listOf(
                    "HTTP/1.1 200 OK",
                    "Content-Type: text/plain",
                    "Content-Length: ${word.length}",
                    "Cache-Control: public, max-age=31536000",
                    "Connection: close",
                    "",
                    word,
                )
            one.getOutputStream().write(answer.joinToString("\r\n").toByteArray())
        }

        override fun close() = socket.close()
    }

    private companion object {
        const val NAME = "kept.${SecureListener.NAME}"
        const val A_WHILE = 1_000L
    }
}
