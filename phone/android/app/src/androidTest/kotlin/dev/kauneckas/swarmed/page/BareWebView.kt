package dev.kauneckas.swarmed.page

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.RenderProcessGoneDetail
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * A WebView that shows the page of these tests and has nothing else of what the app does. A test
 * tries here first whatever it says is shut in the app: a try that reaches nobody here either would
 * show nothing there. The page itself comes with [headers].
 */
@SuppressLint("SetJavaScriptEnabled")
fun bareWebView(
    context: Context,
    headers: Map<String, String> = emptyMap(),
): WebView {
    val workers = ServiceWorkerController.getInstance()
    // The app shuts them for the whole process, which the tests before this one ran in too.
    workers.serviceWorkerWebSettings.blockNetworkLoads = false
    workers.setServiceWorkerClient(
        object : ServiceWorkerClient() {
            override fun shouldInterceptRequest(request: WebResourceRequest) = fileFor(request)
        },
    )
    return WebView(context).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        // Else a window that nobody touched for would be shut here already.
        settings.javaScriptCanOpenWindowsAutomatically = true
        webViewClient =
            object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView,
                    request: WebResourceRequest,
                ) = fileFor(request)?.apply {
                    if (request.isForMainFrame) responseHeaders = headers
                }

                // A test that waits for this page then says so, where Android would end all of them.
                override fun onRenderProcessGone(
                    view: WebView,
                    detail: RenderProcessGoneDetail,
                ) = true
            }
    }
}

/** Takes back what [AndroidWeb.shutOff] set for every WebView of the app. */
fun openNetwork() {
    val lifted = CountDownLatch(1)
    if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
        onMain {
            ProxyController.getInstance().clearProxyOverride(Runnable::run, lifted::countDown)
        }
    }
    check(lifted.await(LONGEST, TimeUnit.SECONDS)) { "the proxy stays" }
}

/** The page's own file, or null for what WebView is to fetch by itself. */
private fun fileFor(request: WebResourceRequest): WebResourceResponse? {
    val path = request.url.toString().substringAfter("$PAGE_ADDRESS/", MISSING)
    val name = path.substringBefore('?').ifEmpty { ROOT_PAGE }
    val body = TestPage.files[name] ?: return null
    return WebResourceResponse(TestPage.typeOf(name), "utf-8", body.inputStream())
}

private const val MISSING = "none"
private const val LONGEST = 10L
