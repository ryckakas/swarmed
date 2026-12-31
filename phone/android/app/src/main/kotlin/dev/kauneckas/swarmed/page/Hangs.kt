package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewRenderProcess
import androidx.webkit.WebViewRenderProcessClient

/**
 * Has a page come anew that hangs with somebody else's HTML in one of its frames.
 *
 * A page and all its frames have one renderer, and one thread in it. So a view that never comes to an
 * end stops the page too: no touch counts there any more, and the user could only end the app. The page
 * that comes in its place begins at its front, where no view shows by itself, and has what was typed.
 *
 * - **Android says that a renderer hangs** once a touch had no answer for some seconds, and again every
 *   few seconds as long as that is so. It is ended at the second time in a row ([ENOUGH]): a page that
 *   only has much to do gets that long, and one that answers in between begins anew.
 * - **Only a page that has a view or an app in it is ended.** One that hangs by itself would do so
 *   again, and what the user did there last would be lost for nothing.
 * - **What comes after is as with each renderer that ends:** another WebView, but not for ever
 *   ([PageOnScreen]).
 */
internal class Hangs(
    /** Whether there is somebody else's HTML in the page now. */
    private val hasDocuments: () -> Boolean,
    private val ends: () -> Unit,
) : WebViewRenderProcessClient() {
    private var inARow = 0

    override fun onRenderProcessUnresponsive(
        view: WebView,
        renderer: WebViewRenderProcess?,
    ) {
        inARow++
        if (inARow >= ENOUGH && hasDocuments()) ends()
    }

    override fun onRenderProcessResponsive(
        view: WebView,
        renderer: WebViewRenderProcess?,
    ) {
        inARow = 0
    }

    private companion object {
        const val ENOUGH = 2
    }
}

/** Where WebView does not say that it hangs, such a page stays until the user ends the app. */
internal fun WebView.hears(hangs: Hangs) {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_CLIENT_BASIC_USAGE)) {
        WebViewCompat.setWebViewRenderProcessClient(this, hangs)
    }
}
