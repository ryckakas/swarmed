package dev.kauneckas.swarmed.page

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.net.http.SslError
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import dev.kauneckas.swarmed.rust.Answer
import java.util.Collections

/** The app's [own] client, with what a test changes of it. */
open class AroundTheClient(
    private val own: WebViewClient,
) : WebViewClient() {
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? = own.shouldInterceptRequest(view, request)

    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest,
    ) = own.shouldOverrideUrlLoading(view, request)

    override fun onPageStarted(
        view: WebView,
        address: String?,
        icon: Bitmap?,
    ) = own.onPageStarted(view, address, icon)

    override fun onReceivedSslError(
        view: WebView,
        handler: SslErrorHandler,
        error: SslError,
    ) = own.onReceivedSslError(view, handler, error)

    override fun onRenderProcessGone(
        view: WebView,
        detail: RenderProcessGoneDetail,
    ) = own.onRenderProcessGone(view, detail)
}

/** Hears where something would have the page itself go, whatever becomes of that. */
class HearsWhereThePageGoes(
    own: WebViewClient,
) : AroundTheClient(own) {
    /** Each address, in order. */
    val asked: MutableList<String> = Collections.synchronizedList(mutableListOf())

    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest,
    ): Boolean {
        if (request.isForMainFrame) asked += request.url.toString()
        return super.shouldOverrideUrlLoading(view, request)
    }
}

/** Has the page's files and what is in its frames come without what the app adds. All its rules stay. */
class LosesHeaders(
    own: WebViewClient,
) : AroundTheClient(own) {
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ) = super.shouldInterceptRequest(view, request)?.apply {
        responseHeaders = responseHeaders.orEmpty() - OF_THE_APP
    }

    private companion object {
        /** A file that the host sends no headers with has the app's alone. */
        val OF_THE_APP =
            given(PageFile(200, emptyMap(), ByteArray(0).inputStream())).responseHeaders.keys
    }
}

/**
 * Has the page's files come without the rule on what a frame of the page may show ([OWN_FRAMES]). All
 * else stays, and so shows whether it holds by itself, also in frames that the rule keeps from coming.
 */
class LetsAnyFrame(
    own: WebViewClient,
) : AroundTheClient(own) {
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ) = super.shouldInterceptRequest(view, request)?.apply {
        responseHeaders =
            responseHeaders.orEmpty().mapValues { (_, value) -> value.replace(OWN_FRAMES, "") }
    }
}

/**
 * Has the page's files and what is in its frames come without the list of what each may connect to, by
 * which not every WebView goes. All else stays, and so shows whether it holds by itself.
 */
class LosesLists(
    own: WebViewClient,
) : AroundTheClient(own) {
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ) = super.shouldInterceptRequest(view, request)?.apply {
        responseHeaders = responseHeaders.orEmpty() - LIST_HEADER
    }
}

/** Hears what is asked for, whatever comes of it. */
class HearsWhatIsAsked(
    own: WebViewClient,
) : AroundTheClient(own) {
    /** Each address, in order. */
    val asked: MutableList<String> = Collections.synchronizedList(mutableListOf())

    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? {
        asked += request.url.toString()
        return super.shouldInterceptRequest(view, request)
    }
}

/** Has these [documents] at the views' address, by their ids, and nothing that the app would add. */
class HasViews(
    own: WebViewClient,
    private val documents: Map<String, Answer>,
) : AroundTheClient(own) {
    /** The id of each document that was asked for, in order. */
    val viewed: MutableList<String> = Collections.synchronizedList(mutableListOf())

    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? {
        val id =
            request.url.toString().substringAfter(
                "$VIEWS_ADDRESS/",
                missingDelimiterValue = "",
            )
        val document = documents[id] ?: return super.shouldInterceptRequest(view, request)
        viewed += id
        return WebResourceResponse("text/html", "utf-8", document.body.inputStream())
    }
}

/**
 * Takes the certificate of a [SecureListener], which nobody has signed, for a good one. No server but
 * the tests' own can have that name, and nothing of this is in the app.
 */
@SuppressLint("WebViewClientOnReceivedSslError")
class AcceptsTheTests(
    own: WebViewClient,
) : AroundTheClient(own) {
    override fun onReceivedSslError(
        view: WebView,
        handler: SslErrorHandler,
        error: SslError,
    ) = if (".${SecureListener.NAME}" in error.url) {
        handler.proceed()
    } else {
        super.onReceivedSslError(view, handler, error)
    }
}

/** Puts what [around] makes of the client that this has in its place, and gives it. */
fun <C : AroundTheClient> WebView.takes(around: (WebViewClient) -> C): C =
    onMain { around(webViewClient).also { webViewClient = it } }
