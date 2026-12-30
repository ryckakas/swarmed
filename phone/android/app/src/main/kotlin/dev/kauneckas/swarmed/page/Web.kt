package dev.kauneckas.swarmed.page

import android.content.Context
import android.util.AndroidRuntimeException
import android.util.Log
import android.view.View
import android.webkit.WebStorage
import androidx.webkit.ProfileStore
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.R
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
     * A new WebView on [screen], an activity, which loads a host's page by [loads]. What that keeps is
     * there for the next one of the same [profile], and for no other. Only after [shutOff].
     */
    fun open(
        screen: Context,
        profile: String,
        loads: PageLoads,
    ): HostView

    /**
     * Has nothing be left of what pages in this [profile] have kept, none of which is open any more.
     * The profile itself stays until a new start of the app can [delete] it.
     */
    fun empty(profile: String)

    /**
     * Deletes these [profiles], and gives those that WebView has no more. It cannot delete one that the
     * app has used since its start, so this is for right after that.
     */
    fun delete(profiles: Set<String>): Set<String>
}

/** One WebView with a host's page in it. All of it is for Android's main thread. */
interface HostView : AutoCloseable {
    val view: View

    /** The last load that has drawn something, as [PageLoads.begun] counts them, and 0 for none. */
    val drew: StateFlow<Int>

    /**
     * Whether it is of no use any more. Its renderer is gone, so that it never shows anything again. Or
     * its page loaded anew while the user chose photos, so that it never has any chosen again.
     */
    val gone: StateFlow<Boolean>

    /**
     * Has the page's text [fontScale] times as large as it is written, and [background] where it has
     * drawn nothing. WebView looks at neither again by itself while it is open.
     */
    fun looks(
        fontScale: Float,
        background: Int,
    )

    /** Has it be at this [place] from now on. A new one is [Place.Behind]. */
    fun isAt(place: Place)

    /**
     * Has its renderer end, where WebView can do that. Only right before [close], and only once the
     * host is forgotten: every WebView with a page of the same host has this renderer.
     */
    fun endsRenderer()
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
        profile: String,
        loads: PageLoads,
    ): HostView {
        check(isShutOff) { "the page could ask the network" }
        return PageView(screen, profile, loads)
    }

    override fun empty(profile: String) {
        withProfiles { it.getProfile(profile)?.webStorage?.empty() }
    }

    override fun delete(profiles: Set<String>): Set<String> {
        profiles.forEach { profile -> withProfiles { it.deleteProfile(profile) } }
        return withProfiles { profiles - it.allProfileNames.toSet() }.orEmpty()
    }

    /** What [does] gives, or null if WebView does not do it: then the next start tries it again. */
    private fun <T> withProfiles(does: (ProfileStore) -> T): T? =
        runCatching {
            if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
                does(ProfileStore.getInstance())
            } else {
                null
            }
        }.onFailure {
            // By its kind alone, as everywhere: the words could have the name.
            Log.w("Swarmed", "WebView left a profile as it is: ${it.javaClass.simpleName}")
        }.getOrNull()

    /** All that WebView can: the older way leaves what is no storage of a page's, such as cookies. */
    private fun WebStorage.empty() {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) {
            WebStorageCompat.deleteBrowsingData(this) {}
        } else {
            deleteAllData()
        }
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
