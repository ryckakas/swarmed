package dev.kauneckas.swarmed.page

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.net.Uri
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.core.net.toUri
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.share.Drawn
import dev.kauneckas.swarmed.share.SharedImage
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowJsResult
import org.robolectric.shadows.ShadowLooper
import org.robolectric.shadows.ShadowToast
import java.lang.reflect.Proxy

/** What the WebView is told when it asks, wherever the page or something in it wants to go. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageClientTest : StartsPages() {
    private val screen: Activity = Robolectric.buildActivity(Activity::class.java).setup().get()
    private val view = WebView(screen)
    private val screens = ScriptedScreens()
    private val photos = PhotoChooser(screen, screens).also { it.takesKey() }
    private val link = ScriptedLink()

    /** What was asked straight at each time, instead of by the proxy that is not there. */
    private val straight = mutableListOf<Set<String>>()
    private val proxy =
        OnlyProxy { rules, done ->
            straight += rules
            done(true)
        }

    /** As in the app, which sets the proxy before there is any WebView. */
    @Before
    fun shutOff() {
        proxy.setAnew {}
        straight.clear()
    }

    /** Whether the WebView asks the network by itself. */
    private var isLetOut = false
    private val way = WayOut(proxy, main = Runnable::run) { isLetOut = it }
    private var gone = 0

    @Test
    fun `the root page is a new load, and each of its files is of that one`() =
        with { client, loads ->
            val page = client.asks("$PAGE_ADDRESS/", isPage = true)
            assertEquals("index.html of one", page.text())
            assertEquals("$POLICY, $OWN_POLICY", page?.responseHeaders?.get(HEADER))
            assertEquals(1, loads.begun.value)
            val script = client.asks("$PAGE_ADDRESS/assets/main.js?v=1")
            assertEquals("assets/main.js of one", script.text())
            assertEquals("text/javascript", script?.mimeType)
            assertEquals("$POLICY, $OWN_POLICY", script?.responseHeaders?.get(HEADER))
            assertEquals(1, loads.begun.value)
        }

    @Test
    fun `a frame or a script that asks for the root page begins no load`() =
        with { client, loads ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            val again = client.asks("$PAGE_ADDRESS/")
            assertEquals("index.html of one", again.text())
            assertEquals("$POLICY, $OWN_POLICY", again?.responseHeaders?.get(HEADER))
            assertEquals(1, loads.begun.value)
        }

    @Test
    fun `whatever else is asked for gets an answer with nothing in it`() =
        with { client, loads ->
            assertRefused(client.asks("$PAGE_ADDRESS/assets/main.js"))
            client.asks("$PAGE_ADDRESS/", isPage = true)
            assertRefused(client.asks("$PAGE_ADDRESS/assets/none.js"))
            assertRefused(client.asks("$PAGE_ADDRESS/assets/main.js", isPage = true))
            assertRefused(client.asks("$PAGE_ADDRESS/", method = "POST", isPage = true))
            assertRefused(client.asks("$VIEWS_ADDRESS/a", method = "POST"), isView = true)
            assertRefused(client.asks("$VIEWS_ADDRESS/a", isPage = true), isView = true)
            assertRefused(client.asks("https://example.com/"))
            assertRefused(client.asks("https://example.com/", isPage = true))
            assertRefused(client.asks("file:///data/data/x"))
            assertEquals(1, loads.begun.value)
            assertEquals("the host is asked for none of it", 0, link.asked.size)
        }

    @Test
    fun `a frame gets the document that the host has for it, by the path of its address`() =
        with { client, _ ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            link.answers = { document("()") }
            val given = client.asks("$VIEWS_ADDRESS/1122?a#b")
            assertEquals("a view", given.text())
            assertEquals("()", given?.responseHeaders?.get(LIST))
            assertEquals("/1122", (link.asked.single().what as Request.What.View).path)
            assertEquals("nothing is opened for it", emptyList<Set<String>>(), straight)
            assertRefused(client.asks("https://api.example.com/"))
        }

    /** A word that is asked for goes with it, so what comes is looked at in one go. */
    @Test
    fun `an image that another app shared comes once, to the page that has its word`() =
        with { client, loads ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            assertRefused(client.asks("$PAGE_ADDRESS/share/a"))
            loads.hears(ScriptedView.HELLO, "first") {}
            runCurrent()
            val calls = checkNotNull(loads.speaking.value)
            val images = listOf<Drawn>(Drawn.Anew("a JPEG".toByteArray()), Drawn.Unread)
            val shared = List(4) { SharedImage { images[it % 2] } }
            val (one, broken, another) = calls.images.opens(shared) { true }
            assertRefused(client.asks("$PAGE_ADDRESS$one", method = "POST"))
            assertRefused(client.asks("$PAGE_ADDRESS$one", isPage = true))
            assertRefused(client.asks("https://example.com$one"))
            val given = checkNotNull(client.asks("$PAGE_ADDRESS$one"))
            assertEquals(200, given.statusCode)
            assertEquals("a JPEG", given.text())
            assertEquals("image/jpeg", given.mimeType)
            val headers =
                mapOf(
                    "Cache-Control" to "no-store",
                    "X-Content-Type-Options" to "nosniff",
                    "Cross-Origin-Resource-Policy" to "same-origin",
                    HEADER to OWN_POLICY,
                    LIST to OWN_LIST,
                )
            assertEquals(headers, given.responseHeaders)
            assertRefused(client.asks("$PAGE_ADDRESS$one"))
            val unread = checkNotNull(client.asks("$PAGE_ADDRESS$broken"))
            assertEquals("not as a door that is shut", 422, unread.statusCode)
            assertEquals("", unread.text())
            client.asks("$PAGE_ADDRESS/", isPage = true)
            assertRefused(client.asks("$PAGE_ADDRESS$another"))
        }

    @Test
    fun `as another host is shown none of its images comes any more`() =
        with { client, loads ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            loads.hears(ScriptedView.HELLO, "first") {}
            runCurrent()
            val calls = checkNotNull(loads.speaking.value)
            val image = SharedImage { Drawn.Anew(ByteArray(1)) }
            val address = calls.images.opens(listOf(image)) { true }.single()
            loads.forgetsWords()
            assertRefused(client.asks("$PAGE_ADDRESS$address"))
        }

    @Test
    fun `a document that does not come is refused, with a list that lets nothing through`() =
        with { client, _ ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            link.answers = { Asked.Answered(json(404, "{}")) }
            assertRefused(client.asks("$VIEWS_ADDRESS/1122"), isView = true)
        }

    @Test
    fun `an app's own origins are asked for by WebView itself, once it is shown, and no other`() =
        with { client, _ ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            val own = "https://api.example.com:8443/a"
            assertRefused(client.asks(own))
            link.answers = { document("""("https://api.example.com:8443")""") }
            assertEquals("a view", client.asks("$VIEWS_ADDRESS/1122").text())
            assertEquals(listOf(setOf("api.example.com:8443")), straight)
            assertTrue(isLetOut)
            for (method in listOf("GET", "POST", "OPTIONS")) {
                assertNull(method, client.asks(own, method))
            }
            assertRefused(client.asks(own, isPage = true))
            assertRefused(client.asks("https://api.example.com/a"))
            assertRefused(client.asks("https://other.example.com:8443/a"))
            assertRefused(client.asks("http://api.example.com:8443/a"))
        }

    @Test
    fun `the app's own addresses never go out, also with a way open to them`() =
        with { client, loads ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            link.answers = { document("()") }
            // No list opens this one: see `ReachTest`.
            assertTrue(way.opens(setOf(Reach("*.swarmed.invalid", 443)), loads.begun.value))
            assertNull("the way is open", client.asks("https://other.swarmed.invalid/"))
            assertEquals("a view", client.asks("$VIEWS_ADDRESS/1122").text())
            assertEquals("index.html of one", client.asks("$PAGE_ADDRESS/").text())
            assertRefused(client.asks("$PAGE_ADDRESS/", method = "POST"))
            assertRefused(client.asks("$VIEWS_ADDRESS/1122", method = "POST"), isView = true)
        }

    @Test
    fun `an app that gets no way out is not shown, and the way is shut as the page loads anew`() =
        with { client, _ ->
            client.asks("$PAGE_ADDRESS/", isPage = true)
            link.answers = { document("""("https://api.example.com")""") }
            way.isShown(false)
            assertRefused(client.asks("$VIEWS_ADDRESS/1122"), isView = true)
            way.isShown(true)
            client.asks("$VIEWS_ADDRESS/1122")
            assertNull(client.asks("https://api.example.com/"))
            client.asks("$PAGE_ADDRESS/", isPage = true)
            assertRefused(client.asks("https://api.example.com/"))
            assertEquals(emptySet<String>(), straight.last())
            assertFalse(isLetOut)
        }

    @Test
    fun `with nothing to load the root page from it is refused too`() =
        with(comes = false) { client, loads ->
            assertRefused(client.asks("$PAGE_ADDRESS/", isPage = true))
            assertTrue(loads.missed.value)
        }

    @Test
    fun `the page may load itself again, and goes nowhere else`() =
        with { client, _ ->
            assertFalse(client.goes("$PAGE_ADDRESS/", touched = false))
            assertFalse(client.goes("$PAGE_ADDRESS/", touched = true))
            assertTrue(client.goes("https://example.com/", touched = true))
            assertTrue(client.goes("https://example.com/", touched = false))
            assertTrue("a frame", client.goes("$PAGE_ADDRESS/", touched = true, isPage = false))
        }

    @Test
    fun `a link that is touched opens in another app, and one that is not does nothing`() {
        val links = LinksOut(screen) { true }
        assertFalse(links.follow("https://example.com/a", touched = false))
        assertNull(started())
        assertFalse(links.follow("https://example.com/a", touched = true))
        assertEquals("https://example.com/a", started()?.dataString)
        assertEquals(0, ShadowToast.shownToastCount())
    }

    @Test
    fun `a page that the user does not see leads them nowhere, and may still load itself`() {
        var isSeen = false
        val links = LinksOut(screen) { isSeen }
        for (address in listOf("https://example.com/a", "tel:110")) {
            assertFalse(links.follow(address, touched = true))
        }
        assertTrue(links.follow("$PAGE_ADDRESS/", touched = true))
        assertNull(started())
        assertEquals(0, ShadowToast.shownToastCount())
        isSeen = true
        links.follow("https://example.com/a", touched = true)
        assertEquals("https://example.com/a", started()?.dataString)
    }

    @Test
    fun `a frame's own link leads nowhere, also when it is touched`() =
        with { client, _ ->
            assertTrue(client.goes("https://example.com/", touched = true, isPage = false))
            assertNull(started())
        }

    @Test
    fun `one line says of every link that was touched that it does not open`() {
        val links = LinksOut(screen) { true }
        for (nowhere in listOf("tel:110", "$PAGE_ADDRESS/other", "$VIEWS_ADDRESS/")) {
            assertSaysSo(nowhere, links)
        }
        assertSaysSo(
            "https://example.com/",
            LinksOut(refusing(ActivityNotFoundException())) { true },
        )
        assertSaysSo("https://example.com/", LinksOut(refusing(SecurityException())) { true })
        assertNull(started())
    }

    @Test
    fun `a page that goes nowhere by itself says nothing, and many presses have one line`() {
        val links = LinksOut(screen) { true }
        links.follow("tel:110", touched = false)
        assertEquals(0, ShadowToast.shownToastCount())
        repeat(20) { links.follow("tel:110", touched = true) }
        val lines = (0 until ShadowToast.shownToastCount()).map { ShadowToast.getLatestToast() }
        assertEquals("the same line each time", 1, lines.toSet().size)
    }

    @Test
    fun `the app stays when the renderer goes`() =
        with { client, _ ->
            assertTrue(client.onRenderProcessGone(view, null))
            assertEquals(1, gone)
        }

    @Test
    fun `whatever a page wants of the phone is refused, and what it prints goes nowhere`() {
        val refuses = RefusesAll(photos) { it }
        val asks = Asks()
        refuses.onPermissionRequest(asks)
        assertEquals(listOf("deny"), asks.log)

        val answers = mutableListOf<List<Any>>()
        val place =
            GeolocationPermissions.Callback { origin, allow, retain ->
                answers += listOf(origin, allow, retain)
            }
        refuses.onGeolocationPermissionsShowPrompt(PAGE_ADDRESS, place)
        assertEquals(listOf(listOf<Any>(PAGE_ADDRESS, false, false)), answers)

        val files = Waits()
        assertTrue(refuses.onShowFileChooser(view, files, Files(accepts = emptyArray())))
        assertNull(files.got)
        assertEquals(emptyList<Intent>(), screens.opened)

        val printed = ConsoleMessage("a word", "main.js", 1, ConsoleMessage.MessageLevel.ERROR)
        assertTrue(refuses.onConsoleMessage(printed))
    }

    @Test
    fun `photos are chosen by the user, until the page loads anew`() =
        with { client, _ ->
            val chosen = Waits()
            val asked = Files(accepts = arrayOf("image/*"))
            assertTrue(RefusesAll(photos) { it }.onShowFileChooser(view, chosen, asked))
            assertEquals(1, screens.opened.size)
            assertFalse(chosen.isOver)
            client.onPageStarted(view, "$PAGE_ADDRESS/", null)
            assertNull(chosen.got)
            assertEquals("in this WebView nothing could be chosen any more", 1, gone)
        }

    @Test
    fun `a field that may be a frame's is answered at once, also while the user chooses`() {
        val refuses = RefusesAll(photos) { accepts -> accepts.filter { it == "image/*" }.drop(1) }
        val page = RefusesAll(photos) { it }
        val photo = Files(accepts = arrayOf("image/*"))
        assertNull(Waits().also { refuses.onShowFileChooser(view, it, photo) }.got)
        val chosen = Waits().also { page.onShowFileChooser(view, it, photo) }
        assertNull(Waits().also { refuses.onShowFileChooser(view, it, photo) }.got)
        assertFalse("the page's own goes on", chosen.isOver)
        assertEquals(1, screens.opened.size)
    }

    @Test
    fun `a load anew with nothing being chosen keeps the WebView, the first load too`() =
        with { client, _ ->
            client.onPageStarted(view, "$PAGE_ADDRESS/", null)
            val asked = Files(accepts = arrayOf("image/*"))
            val chosen = Waits()
            RefusesAll(photos) { it }.onShowFileChooser(view, chosen, asked)
            screens.ends(Activity.RESULT_CANCELED)
            assertNull(chosen.got)
            client.onPageStarted(view, "$PAGE_ADDRESS/", null)
            assertEquals(0, gone)
        }

    @Test
    fun `a dialog of the page's is cancelled without a look, and none keeps a page that goes`() {
        val refuses = RefusesAll(photos) { it }
        val words = "Sure?"
        val alert = Said(JsResult::class.java)
        assertTrue(refuses.onJsAlert(view, PAGE_ADDRESS, words, alert.given))
        assertEquals("cancelled", alert.answer)
        val confirm = Said(JsResult::class.java)
        assertTrue(refuses.onJsConfirm(view, PAGE_ADDRESS, words, confirm.given))
        assertEquals("cancelled", confirm.answer)
        val prompt = Said(JsPromptResult::class.java)
        assertTrue(refuses.onJsPrompt(view, PAGE_ADDRESS, words, null, prompt.given))
        assertEquals("cancelled", prompt.answer)
        val goes = Said(JsResult::class.java)
        assertTrue(refuses.onJsBeforeUnload(view, PAGE_ADDRESS, words, goes.given))
        assertEquals("confirmed", goes.answer)
    }

    private fun assertSaysSo(
        address: String,
        links: LinksOut,
    ) {
        ShadowToast.reset()
        assertFalse(address, links.follow(address, touched = true))
        ShadowLooper.idleMainLooper()
        assertEquals(address, 1, ShadowToast.shownToastCount())
        assertEquals("This link cannot be opened.", ShadowToast.getTextOfLatestToast())
    }

    private fun assertRefused(
        answer: WebResourceResponse?,
        isView: Boolean = false,
    ) {
        assertEquals(403, checkNotNull(answer) { "it goes out" }.statusCode)
        assertEquals("", answer.text())
        assertEquals(if (isView) "()" else OWN_LIST, answer.responseHeaders[LIST])
    }

    private fun document(list: String): Asked =
        Asked.Answered(Answer(200, mapOf(LIST to list), "a view".toByteArray()))

    private fun started(): Intent? = shadowOf(screen).nextStartedActivity

    private fun refusing(why: RuntimeException): Context =
        object : ContextWrapper(screen) {
            override fun startActivity(intent: Intent) = throw why
        }

    private fun with(
        comes: Boolean = true,
        does: suspend TestScope.(PageClient, PageLoads) -> Unit,
    ) = started { app ->
        val host = ScriptedUiHost(one)
        app.follows(host)
        if (comes) host.comes()
        runCurrent()
        val loads = Loading(this, app.ui, link).loads
        does(PageClient(loads, LinksOut(screen) { true }, photos, way) { gone++ }, loads)
    }

    private fun PageClient.asks(
        address: String,
        method: String = "GET",
        isPage: Boolean = false,
    ) = shouldInterceptRequest(view, Wants(address, method, isPage))

    private fun PageClient.goes(
        address: String,
        touched: Boolean,
        isPage: Boolean = true,
    ) = shouldOverrideUrlLoading(view, Wants(address, "GET", isPage, touched))

    private fun WebResourceResponse?.text() = this?.data?.readBytes()?.let(::String)

    private class Wants(
        private val address: String,
        private val method: String,
        private val isPage: Boolean,
        private val touched: Boolean = false,
    ) : WebResourceRequest {
        override fun getUrl(): Uri = address.toUri()

        override fun isForMainFrame(): Boolean = isPage

        override fun isRedirect(): Boolean = false

        override fun hasGesture(): Boolean = touched

        override fun getMethod(): String = method

        override fun getRequestHeaders(): Map<String, String> = emptyMap()
    }

    /** What a field for files asks for. Its title and its name for the file go nowhere. */
    private class Files(
        private val accepts: Array<String>,
    ) : android.webkit.WebChromeClient.FileChooserParams() {
        override fun getMode(): Int = MODE_OPEN

        override fun getAcceptTypes(): Array<String> = accepts

        override fun isCaptureEnabled(): Boolean = false

        override fun getTitle(): CharSequence = "a title"

        override fun getFilenameHint(): String = "../a.txt"

        override fun createIntent(): Intent = Intent()
    }

    /** What a dialog is answered with. Only WebView makes one, so Android hides how. */
    private class Said<T : JsResult>(
        kind: Class<T>,
    ) {
        private var isConfirmed = false
        private val hears = JsResult::class.java.declaredClasses.single()
        private val receiver =
            Proxy.newProxyInstance(hears.classLoader, arrayOf(hears)) { _, _, _ ->
                isConfirmed = true
                null
            }
        val given: T = kind.getDeclaredConstructor(hears).newInstance(receiver)

        val answer: String
            get() =
                when {
                    Shadow.extract<ShadowJsResult>(given).wasCancelled() -> "cancelled"
                    isConfirmed -> "confirmed"
                    else -> "nothing"
                }
    }

    private class Asks : PermissionRequest() {
        val log = mutableListOf<String>()

        override fun getOrigin(): Uri = PAGE_ADDRESS.toUri()

        override fun getResources(): Array<String> = arrayOf(RESOURCE_VIDEO_CAPTURE)

        override fun grant(resources: Array<String>) {
            log += "grant"
        }

        override fun deny() {
            log += "deny"
        }
    }

    private companion object {
        const val HEADER = "Content-Security-Policy"
        const val LIST = "Connection-Allowlist"
    }
}
