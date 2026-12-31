package dev.kauneckas.swarmed.page

import android.content.Context
import android.util.AndroidRuntimeException
import android.view.View
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.R
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import kotlin.time.Duration.Companion.seconds

/** What the app needs of Android's WebView, all of it on Android's main thread. */
interface Web {
    /** Why it cannot show a host's page, or null if it can: see [misfitOf]. */
    fun misfit(): Misfit?

    /**
     * Has every WebView of the app ask the network by way of a proxy that is not there, for as long
     * as the app runs, but for what a [WayOut] has open. False if that did not work, and then no page
     * may be loaded.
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
     * Deletes these [profiles], and gives those of which nothing is left on the phone. It cannot delete
     * one that the app has used since its start, by a page or by [empty], and any other it can, whatever
     * pages there are.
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
    private val proxy = OnlyProxy(::sets)

    /** One, as there is one of this in the app: it looks at WebView's folders once in a process. */
    internal val profiles =
        Profiles(
            AndroidProfiles,
            ProfileFolders(File(app.dataDir, "app_webview"), File(app.cacheDir, "WebView")),
        )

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
        proxy.setAnew(done::complete)
        isShutOff = withTimeoutOrNull(LONGEST) { done.await() } == true
        return isShutOff
    }

    private fun sets(
        straight: Set<String>,
        done: (Boolean) -> Unit,
    ) {
        val nobody = ProxyConfig.Builder().addProxyRule(NOBODY).removeImplicitRules()
        straight.forEach(nobody::addBypassRule)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
            ProxyController
                .getInstance()
                .setProxyOverride(nobody.build(), app.mainExecutor) { done(true) }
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
        profiles.areReady()
        return PageView(screen, profile, loads, proxy)
    }

    override fun empty(profile: String) = profiles.empty(profile)

    override fun delete(profiles: Set<String>): Set<String> = this.profiles.delete(profiles)

    private companion object {
        /** The app's own way to a page, and what it shuts the page in with. */
        val NEEDED =
            listOf(
                WebViewFeature.WEB_MESSAGE_LISTENER,
                WebViewFeature.PROXY_OVERRIDE,
                WebViewFeature.DOCUMENT_START_SCRIPT,
                WebViewFeature.MULTI_PROFILE,
            )

        /** The proxy that is not there: on the phone itself, no app can listen on a port this low. */
        const val NOBODY = "http://127.0.0.1:1"

        /** It takes a moment. After this long something is wrong. */
        val LONGEST = 10.seconds
    }
}
