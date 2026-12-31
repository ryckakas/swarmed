package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/**
 * Has a script of the app's run in the page, and in each frame that it loads, before their own. It
 * takes away what they have no use for. [AndroidWeb.misfit] says so of a WebView without this.
 *
 * **A frame that has nothing loaded still has all of it.** No script of the app's runs in one, such as
 * one that the page has just made, and the page can use what is there. So this is never all that keeps
 * something from a page: each of the two below is refused elsewhere as well.
 *
 * - **What connects to another address,** beside [OWN_LIST]: the page reaches none but its own,
 *   whatever way a script tries. An empty frame goes by the list of the page that made it.
 *   **It stays in the frames that show a view or an MCP app,** which their own list keeps from every
 *   other address. The check there ([Views]) finds out by just this whether WebView goes by that
 *   list. Without it, it could not tell the two apart, and would say no.
 * - **What opens files without a field for them,** the three `show…Picker`. They ask for a file that
 *   the page may also write to, for a place to save something and for a folder. The page uses a field
 *   alone, which only ever reads. They come to the app as a field does, and [photosWanted] refuses
 *   them.
 */
internal fun WebView.leavesOut() {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
        WebViewCompat.addDocumentStartJavaScript(this, WITHOUT, setOf("*"))
    }
}

/** It cannot be set again, so that no script brings it back. */
private const val WITHOUT = """
(() => {
    const connects = ["RTCPeerConnection", "webkitRTCPeerConnection"];
    for (const name of [
        ...(location.origin === "$VIEWS_ADDRESS" ? [] : connects),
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
