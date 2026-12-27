package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/**
 * Has a script of the app's run in the page, and in each frame that it loads, before their own. It
 * takes away what none of them has a use for, beside [OWN_LIST]: the page reaches no address but its
 * own, whatever way a script tries. [AndroidWeb.fits] is false for a WebView without this.
 */
internal fun WebView.leavesOut() {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addDocumentStartJavaScript(this, WITHOUT, setOf("*"))
    }
}

/** It cannot be set again, so that no script brings it back. */
private const val WITHOUT = """
(() => {
    for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection"]) {
        Object.defineProperty(window, name, {
            value: undefined,
            writable: false,
            configurable: false,
        });
    }
})();
"""
