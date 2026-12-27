package dev.kauneckas.swarmed.page

import android.content.Context
import android.util.AndroidRuntimeException
import android.view.View
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.Duration.Companion.seconds

/** What the app needs of Android's WebView, all of it on Android's main thread. */
interface Web {
    /** Why it cannot show a host's page, or null if it can: see [misfitOf]. */
    fun misfit(): Misfit?

    /**
     * Has every WebView of the app ask the network by way of a proxy that is not there, for as long
     * as the app runs. False if that did not work, and then no page may be loaded.
     */
    suspend fun shutOff(): Boolean

    /**
     * A new WebView on [screen], an activity, which loads the page of [host]. What that keeps is there
     * for the next one of the same host, and for no other. Only after [shutOff].
     */
    fun open(
        screen: Context,
        host: HostId,
        loads: PageLoads,
    ): HostView
}

/** One WebView with a host's page in it. All of it is for Android's main thread. */
interface HostView : AutoCloseable {
    val view: View

    /** The last load that has drawn something, as [PageLoads.begun] counts them, and 0 for none. */
    val drew: StateFlow<Int>

    /** Whether its renderer is gone. It shows nothing any more then, and never will. */
    val gone: StateFlow<Boolean>

    /**
     * Has the page's text [fontScale] times as large as it is written, and [background] where it has
     * drawn nothing. WebView looks at neither again by itself while it is open.
     */
    fun looks(
        fontScale: Float,
        background: Int,
    )
}

/** The WebView of the phone, which its user updates as they update an app. */
class AndroidWeb(
    private val app: Context,
) : Web {
    private var isShutOff = false

    override fun misfit(): Misfit? =
        misfitOf(
            // One that is there without a name for its version is not none.
            version = WebViewCompat.getCurrentWebViewPackage(app)?.run { versionName.orEmpty() },
            lowest = app.resources.getInteger(R.integer.lowest_webview),
            hasAll = hasAllOf(NEEDED),
        )

    /** Android says by a failure that there is no WebView, or that it is just being updated. */
    private fun hasAllOf(features: List<String>): Boolean =
        try {
            features.all(WebViewFeature::isFeatureSupported)
        } catch (_: AndroidRuntimeException) {
            false
        }

    /** Sets it anew each time, so that what else may have set another way out does not matter. */
    override suspend fun shutOff(): Boolean {
        val done = CompletableDeferred<Boolean>()
        // Whatever is in the way: without this no page is loaded, and the user is told.
        runCatching { override(done::complete) }.onFailure { done.complete(false) }
        isShutOff = withTimeoutOrNull(LONGEST) { done.await() } == true
        return isShutOff
    }

    private fun override(done: (Boolean) -> Unit) {
        val nobody =
            ProxyConfig
                .Builder()
                .addProxyRule(NOBODY)
                .removeImplicitRules()
                .build()
        if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            ProxyController
                .getInstance()
                .setProxyOverride(nobody, app.mainExecutor) { done(true) }
        } else {
            done(false)
        }
    }

    override fun open(
        screen: Context,
        host: HostId,
        loads: PageLoads,
    ): HostView {
        check(isShutOff) { "the page could ask the network" }
        return PageView(screen, host, loads)
    }

    private companion object {
        /** The app's own way to a page, and what it shuts the page in with. */
        val NEEDED =
            listOf(
                WebViewFeature.WEB_MESSAGE_LISTENER,
                WebViewFeature.PROXY_OVERRIDE,
                WebViewFeature.DOCUMENT_START_SCRIPT,
                WebViewFeature.MULTI_PROFILE,
            )

        /**
         * The proxy that is not there. It is on the phone itself, where no app can listen on a port
         * this low. This holds what [PageClient] is never asked about, such as a web socket or a
         * connection that a page has WebView make ahead of time.
         */
        const val NOBODY = "http://127.0.0.1:1"

        /** It takes a moment. After this long something is wrong. */
        val LONGEST = 10.seconds
    }
}
