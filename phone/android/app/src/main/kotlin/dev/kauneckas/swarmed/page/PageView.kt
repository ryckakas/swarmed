package dev.kauneckas.swarmed.page

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.webkit.CookieManager
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewMediaIntegrityApiStatusConfig
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * The WebView that shows a host's page. What it may do is set before it loads anything:
 *
 * - **Whatever it asks for, the app answers** ([PageClient]), from the page's own files or not at all.
 * - **It says something to the app in one way,** `swarmedApp`, which only the page itself has and none
 *   of the frames in it.
 * - **It does not get what it has no use for** ([leavesOut], and the headers of [given]).
 * - **Nothing of it stays on the phone** but what the page keeps in the web's own storage, such as how
 *   wide its columns are. No cookie, no cache, no state that Android saves, no line in its log.
 *
 * The steps below are in the order in which they were tried together. What is set once for the whole
 * app comes before all of them: [AndroidWeb.shutOff].
 */
internal class PageView(
    screen: Context,
    private val loads: PageLoads,
) : HostView {
    private val main = screen.mainExecutor
    private val drawn = MutableStateFlow(0)
    private val over = MutableStateFlow(false)
    private var closed = false
    private val web = WebView(screen)

    override val view: View get() = web
    override val drew: StateFlow<Int> = drawn.asStateFlow()
    override val gone: StateFlow<Boolean> = over.asStateFlow()

    init {
        // Without these a page finds that the window has no height.
        web.layoutParams = ViewGroup.LayoutParams(MATCH_PARENT, MATCH_PARENT)
        profile().refuses()
        web.shutIn()
        web.hearsNoInsets()
        web.leavesOut()
        listens()
        web.webViewClient = PageClient(loads, LinksOut(screen)) { over.value = true }
        web.webChromeClient = RefusesAll()
        val debuggable = screen.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        WebView.setWebContentsDebuggingEnabled(debuggable)
        web.loadUrl("$PAGE_ADDRESS/")
    }

    override fun looks(
        fontScale: Float,
        background: Int,
    ) {
        web.settings.textZoom = (fontScale * PERCENT).roundToInt()
        web.setBackgroundColor(background)
    }

    override fun close() {
        if (closed) return
        closed = true
        // A WebView may only be destroyed once it is out of the window.
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }

    /** Without this a page would never be seen, and [AndroidWeb.fits] is false for such a WebView. */
    private fun listens() {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(web, OBJECT, setOf(PAGE_ADDRESS), ::hears)
        }
    }

    /** Each frame of the page's own address has the object too, so [isMainFrame] has to be looked at. */
    private fun hears(
        @Suppress("unused") view: WebView,
        message: WebMessageCompat,
        from: Uri,
        isMainFrame: Boolean,
        way: JavaScriptReplyProxy,
    ) {
        val isPage = isMainFrame && from.toString() == PAGE_ADDRESS
        val text = message.takeIf { isPage && it.type == WebMessageCompat.TYPE_STRING }?.data
        if (closed || text == null) return
        val lives = loads.hears(text, way) { said -> main.execute { says(said, way) } }
        if (lives != null) draws(lives)
    }

    private fun says(
        text: String,
        way: JavaScriptReplyProxy,
    ) {
        if (closed) return
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            way.postMessage(text)
        }
    }

    /** Notes that the load [number] is on the screen with what it has made of itself up to now. */
    private fun draws(number: Int) {
        val callback =
            object : WebView.VisualStateCallback() {
                override fun onComplete(requestId: Long) {
                    drawn.value = max(drawn.value, number)
                }
            }
        web.postVisualStateCallback(number.toLong(), callback)
    }

    private companion object {
        /** What the page knows the app by: `appPort` in `ui/src/api/bridge.ts`. */
        const val OBJECT = "swarmedApp"
        const val PERCENT = 100
    }
}

/** What WebView keeps for all pages of one profile, and what may run without a page. */
private class PageProfile(
    private val cookies: CookieManager,
    private val workers: ServiceWorkerController,
) {
    /** Has it take no cookie, and no service worker, which would go on after its page. */
    fun refuses() {
        cookies.setAcceptCookie(false)
        workers.serviceWorkerWebSettings.apply {
            cacheMode = WebSettings.LOAD_NO_CACHE
            allowContentAccess = false
            allowFileAccess = false
            blockNetworkLoads = true
        }
        workers.setServiceWorkerClient(
            object : ServiceWorkerClient() {
                override fun shouldInterceptRequest(request: WebResourceRequest) = refused()
            },
        )
    }
}

/**
 * The profile that a WebView is in: WebView's default one. **This is the one place to choose
 * another,** by `WebViewCompat.setProfile` before anything else is done with the WebView, and to give
 * that one's cookies and service workers here: what is set on the default one does not count in it.
 */
private fun profile(): PageProfile {
    val workers = ServiceWorkerController.getInstance()
    return PageProfile(CookieManager.getInstance(), workers)
}

/** What the WebView may do by itself, which is as little as the page can do with. */
@SuppressLint("SetJavaScriptEnabled") // The page is a program.
internal fun WebView.shutIn() {
    settings.apply {
        javaScriptEnabled = true
        domStorageEnabled = true
        cacheMode = WebSettings.LOAD_NO_CACHE
        allowFileAccess = false
        allowContentAccess = false
        blockNetworkLoads = true
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        setGeolocationEnabled(false)
        // A new window becomes a link that the page follows, and so is looked at as one.
        setSupportMultipleWindows(false)
        javaScriptCanOpenWindowsAutomatically = false
        setSupportZoom(false)
        builtInZoomControls = false
        displayZoomControls = false
    }
    if (WebViewFeature.isFeatureSupported(WebViewFeature.WEBVIEW_MEDIA_INTEGRITY_API_STATUS)) {
        val off = WebViewMediaIntegrityApiStatusConfig.WEBVIEW_MEDIA_INTEGRITY_API_DISABLED
        WebSettingsCompat.setWebViewMediaIntegrityApiStatus(
            settings,
            WebViewMediaIntegrityApiStatusConfig.Builder(off).build(),
        )
    }
    // The words on the page are the user's: neither Android nor an app that fills in forms gets them.
    isSaveEnabled = false
    importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
}

/** Whatever the WebView stands in has made the room for all of these already. */
internal fun WebView.hearsNoInsets() {
    val made =
        WindowInsetsCompat.Type.ime() or WindowInsetsCompat.Type.systemBars() or
            WindowInsetsCompat.Type.displayCutout()
    ViewCompat.setOnApplyWindowInsetsListener(this) { view, insets ->
        val none = WindowInsetsCompat.Builder(insets).setInsets(made, Insets.NONE).build()
        ViewCompat.onApplyWindowInsets(view, none)
    }
}
