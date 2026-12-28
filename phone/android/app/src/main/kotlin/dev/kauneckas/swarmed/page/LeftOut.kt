package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/**
 * Has a script of the app's run in the page, and in each frame that it loads, before their own. It
 * takes away what none of them has a use for. [AndroidWeb.misfit] says so of a WebView without this.
 *
 * - **What connects to another address,** beside [OWN_LIST]: the page reaches none but its own,
 *   whatever way a script tries.
 * - **What opens files without a field for them,** the three `show…Picker`. They come to the app as a
 *   field does, but `showOpenFilePicker` can go on to ask to write to the photo that the user picked,
 *   and only newer versions of Android tell the app so. The other two are for a place to save
 *   something and for a folder. The page uses a field alone, which only ever reads.
 */
internal fun WebView.leavesOut() {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addDocumentStartJavaScript(this, WITHOUT, setOf("*"))
    }
}

/** It cannot be set again, so that no script brings it back. */
private const val WITHOUT = """
(() => {
    for (const name of [
        "RTCPeerConnection",
        "webkitRTCPeerConnection",
        "showOpenFilePicker",
        "showSaveFilePicker",
        "showDirectoryPicker",
    ]) {
        Object.defineProperty(window, name, {
            value: undefined,
            writable: false,
            configurable: false,
        });
    }
})();
"""
