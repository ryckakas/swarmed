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
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.CustomHeader
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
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
 * - **Whatever it asks for, the app answers** ([PageClient]), from the page's own files, with what its
 *   host has for its frames, or not at all. Only an MCP app gets out, to what it declared ([WayOut]).
 * - **It says something to the app in one way,** `swarmedApp`, which only the page itself has and none
 *   of the frames in it.
 * - **It does not get what it has no use for** ([leavesOut], and the headers of [given]).
 * - **Nothing of it stays on the phone** but what the page keeps in the web's own storage, such as how
 *   wide its columns are. No cookie, no cache, no state that Android saves, no line in its log.
 * - **What does stay is for the pages of the same host alone** ([movesTo]).
 * - **What an MCP app asks for says little of the phone,** and not that it has this app
 *   ([saysNoMoreThan] and [namesNoApp]).
 * - **It rests while its host is not the one that is shown** ([isAt]).
 * - **It does not hang for good** because of what is in one of its frames ([Hangs]).
 *
 * The steps below are in the order in which they were tried together. What is set once for the whole
 * app comes before all of them: [AndroidWeb.shutOff].
 */
internal class PageView(
    screen: Context,
    profile: String,
    private val loads: PageLoads,
    proxy: OnlyProxy,
) : HostView {
    private val main = screen.mainExecutor
    private val drawn = MutableStateFlow(0)
    private val over = MutableStateFlow(false)
    private var closed = false
    private var place = Place.Behind
    private val web = TouchedWeb(screen)
    private val photos =
        PhotoChooser(screen, (screen as ActivityResultRegistryOwner).activityResultRegistry) {
            loads.speaking.value?.keepsNow()
        }

    private val way = WayOut(proxy, main) { web.settings.blockNetworkLoads = !it }

    override val view: View get() = web
    override val drew: StateFlow<Int> = drawn.asStateFlow()
    override val gone: StateFlow<Boolean> = over.asStateFlow()

    init {
        // No page is in the default one. Should one ever be, it finds the same there.
        refuse(CookieManager.getInstance(), ServiceWorkerController.getInstance())
        web.movesTo(profile)
        // What the last page here left, which Android mostly ends with the app, so without [close].
        web.clearCache(true)
        // Without these a page finds that the window has no height.
        web.layoutParams = ViewGroup.LayoutParams(MATCH_PARENT, MATCH_PARENT)
        web.shutIn()
        web.hearsNoInsets()
        web.leavesOut()
        listens()
        val links = LinksOut(screen) { place == Place.Seen }
        web.webViewClient = PageClient(loads, links, photos, way) { over.value = true }
        web.webChromeClient = RefusesAll(photos, loads::photosFor)
        web.hears(Hangs(loads::hasDocuments) { web.endsRenderer() })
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

    /**
     * - **One that waits is paused,** which ends its animations and has its timers come once a second.
     *   After a minute WebView stops the page altogether. It has what was typed there, but hears
     *   nothing of what the app says to it until it is shown again, and then all of it in order. So
     *   nothing may wait for an answer from it. `WebView.pauseTimers` would stop every WebView of the
     *   app, the one that the user sees too.
     * - **Its renderer is the first to go,** as nobody would miss it at once. Each profile has a renderer
     *   of its own, so the other host's page stays. While it is shown the renderer is as important as
     *   the app, also when the user has another app before them: what they typed is still wanted.
     */
    override fun isAt(place: Place) {
        if (closed) return
        val waited = this.place == Place.Waits
        val waits = place == Place.Waits
        this.place = place
        web.isSeen(place == Place.Seen)
        way.isShown(!waits)
        if (!waits) photos.takesKey()
        if (waits != waited) rests(waits)
    }

    private fun rests(rests: Boolean) {
        if (rests) {
            loads.forgetsWords()
            photos.letsGo()
            web.onPause()
            web.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_WAIVED, true)
            web.visibility = View.INVISIBLE
        } else {
            web.onResume()
            web.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
            web.visibility = View.VISIBLE
        }
    }

    /**
     * WebView may keep the renderer of a page that is closed, to have it for the next one, and all that
     * the page said is still in its memory. The app hears of this end no more, as [close] is next.
     */
    override fun endsRenderer() {
        if (!closed) web.endsRenderer()
    }

    override fun close() {
        if (closed) return
        closed = true
        way.close()
        photos.close()
        // It takes nothing from there, as it is told, and keeps what an MCP app was sent all the same.
        web.clearCache(true)
        // A WebView may only be destroyed once it is out of the window.
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
    }

    /** Without this a page would never be seen, and [AndroidWeb.misfit] names such a WebView. */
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

/**
 * Puts the WebView into the [profile] of a host, which has a web storage of its own, so that no host's
 * page finds what another's has kept. This has to come before anything else is done with the WebView.
 * [AndroidWeb.misfit] names a WebView without profiles.
 *
 * - **A profile begins with WebView's own settings,** whatever the default one has, so [refuse] is
 *   for each.
 * - **Its name does not say which host it is for.** WebView takes any name, and counts its folders by
 *   itself. It can lose that count, and would then give a folder of one host to the next: the app sees
 *   to it that none is left for that ([Profiles]).
 * - **Each pairing has a new one,** so that nothing of a host that was forgotten is found again when
 *   it is paired anew. The old one is emptied at once ([Web.empty]). It is deleted at the next start,
 *   before any page is shown: `ProfileStore.deleteProfile` throws in a process that has used the
 *   profile, also after its last WebView is gone. One that this process has not used is deleted at
 *   any time, beside pages in others.
 */
private fun WebView.movesTo(profile: String) {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
        val its = ProfileStore.getInstance().getOrCreateProfile(profile)
        WebViewCompat.setProfile(this, profile)
        refuse(its.cookieManager, its.serviceWorkerController)
        its.namesNoApp()
    } else {
        error("a page would share what it keeps with other hosts' pages")
    }
}

/**
 * Has the profile that [cookies] and [workers] are of take no cookie, and no service worker, which
 * would go on after its page. This counts in that profile alone, and WebView says nothing of a page
 * in one where it was left out.
 */
private fun refuse(
    cookies: CookieManager,
    workers: ServiceWorkerController,
) {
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

/**
 * WebView puts the app's ID into a header of whatever it asks the network for, and nothing turns that
 * off any more. One of the app's own by the same name takes its place, and has nothing in it. That
 * counts for each frame that is loaded after this.
 *
 * A WebView that cannot do it goes on to name the app. That is no reason to show no page at all.
 */
private fun Profile.namesNoApp() {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.CUSTOM_REQUEST_HEADERS)) {
        addCustomHeader(CustomHeader("X-Requested-With", "", setOf("*")))
    }
}

/**
 * A browser's name for itself, [userAgent], as Chrome has it for everybody on Android: without the
 * phone's model and build and the full version of either. Once WebView has another one than its own, it
 * says none of that when a script asks for it either.
 */
internal fun saysNoMoreThan(userAgent: String): String =
    userAgent
        .replace(Regex("""\(Linux; [^)]*\)"""), "(Linux; Android 10; K)")
        .replace(Regex("""Version/\S+ """), "")
        .replace(Regex("""Chrome/(\d+)\S*"""), "Chrome/$1.0.0.0")

private fun WebView.endsRenderer() {
    if (
        WebViewFeature.isFeatureSupported(WebViewFeature.GET_WEB_VIEW_RENDERER) &&
        WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_TERMINATE)
    ) {
        WebViewCompat.getWebViewRenderProcess(this)?.terminate()
    }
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
        userAgentString = saysNoMoreThan(userAgentString.orEmpty())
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
