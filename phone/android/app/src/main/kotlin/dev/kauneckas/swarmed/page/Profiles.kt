package dev.kauneckas.swarmed.page

import android.util.Log
import android.webkit.WebStorage
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewFeature

/**
 * What is asked of WebView itself about the profiles of hosts. Each of these loads it, and throws
 * whatever WebView does.
 */
internal interface OwnProfiles {
    /**
     * The names of all that it knows but the default one. **Null if it does not say,** and never an empty
     * set for that: with that one every folder of a profile is nobody's.
     */
    fun names(): Set<String>?

    /**
     * Deletes this one, or gives false if it knows no such. It throws if the app has used it since its
     * start.
     */
    fun delete(name: String): Boolean

    /** Has nothing be left of what pages have kept in this one, if it knows it. */
    fun empty(name: String)
}

/**
 * The profiles in WebView that hosts' pages are in, each with a folder that no other host's page may
 * ever get.
 *
 * **WebView alone does not see to that.** It counts the folders, and writes its list of which profile
 * has which about ten seconds after a change, or at once when its window goes out of sight. A crash, or
 * an update of the app while a page is in front, ends the process before that. Then the folder is there
 * with all that the page kept, and WebView knows of no such profile: it gives the number, and the folder
 * with what is in it, to the next new one, which may be another host's.
 *
 * - **So the folders that are no profile's go before the app uses any** ([areReady]). That is the first
 *   thing done with profiles in a process, since what is made after it is not in the list yet. It loads
 *   WebView, so it waits until something else needs that: not for a locked app, nor for a push.
 * - **Where it is not certain whose a folder is, it stays,** and so does what WebView did not say. A
 *   folder too many would be what a paired host's page has kept. The page opens all the same, one line
 *   in the log says that it was so, and the next start looks again.
 * - **A profile is gone once nothing of it is left on the phone,** and not as soon as WebView knows none
 *   by that name: that is also so for one whose folder was left behind ([delete]).
 * - **A name can stay in WebView's list without a folder,** where the process ended right after WebView
 *   deleted that profile. That does no harm, and nothing is done about it: the name is a random one that
 *   says nothing of any host, and WebView does not give its number again.
 * - **One more file goes by the folder's number and is left,** among the app's `shared_prefs`: its name
 *   begins with `WebViewProfilePrefs` and ends in that of the folder, and the next profile with the
 *   number opens it again. It holds only what the user answered to a page that asks where they are. The
 *   app has that turned off (`PageView.kt`) and refuses it each time ([RefusesAll]), so nothing is in
 *   it. Whoever has WebView keep something there has to see to it here too.
 *
 * All of it is for Android's main thread. The app has one of these in a process. Another one there, as in
 * tests, deletes nothing that is in use, since WebView's names and its list have to be the same. That
 * would not hold for a profile that is deleted and made again under the same name before WebView has
 * written its list, which the app never does: each pairing has a new name.
 */
internal class Profiles(
    private val own: OwnProfiles,
    private val folders: ProfileFolders,
) {
    /**
     * Whether nothing is left in the folders of profiles that WebView does not know, or null before that
     * was looked at. It is for tests: the app has only what [delete] gives.
     */
    var isSure: Boolean? = null
        private set

    /** To be called before the app does anything with a profile. */
    fun areReady() {
        if (isSure != null) return
        val kept =
            tries("Folders of WebView's profiles stay as they are") {
                folders.keepOnly(checkNotNull(own.names()))
            }
        isSure = kept != null
    }

    /** See [Web.empty]. */
    fun empty(profile: String) {
        areReady()
        tries(LEFT) { own.empty(profile) }
    }

    /** See [Web.delete]. */
    fun delete(profiles: Set<String>): Set<String> {
        areReady()
        return profiles.filterTo(mutableSetOf()) { profile ->
            // One that WebView does not know can still have a folder, unless none is left of those.
            tries(LEFT) { own.delete(profile) || isSure == true } == true
        }
    }

    /** What [does] gives, or null if it fails: then the next start tries it again. */
    private fun <T> tries(
        otherwise: String,
        does: () -> T,
    ): T? =
        runCatching(does)
            // By its kind alone, as everywhere: the words could have the name.
            .onFailure { Log.w("Swarmed", "$otherwise: ${it.javaClass.simpleName}") }
            .getOrNull()

    private companion object {
        const val LEFT = "WebView left a profile as it is"
    }
}

/** Those of the phone's WebView. */
internal object AndroidProfiles : OwnProfiles {
    override fun names(): Set<String>? {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return null
        val all = ProfileStore.getInstance().allProfileNames.toSet()
        // It always has that one. Without it this is no answer that the app could go by.
        return (all - Profile.DEFAULT_PROFILE_NAME).takeIf { it != all }
    }

    override fun delete(name: String): Boolean =
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            ProfileStore.getInstance().deleteProfile(name)
        } else {
            error("this WebView has no profiles")
        }

    override fun empty(name: String) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            ProfileStore
                .getInstance()
                .getProfile(name)
                ?.webStorage
                ?.empty()
        }
    }

    /** All that WebView can: the older way leaves what is no storage of a page's, such as cookies. */
    private fun WebStorage.empty() {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) {
            WebStorageCompat.deleteBrowsingData(this) {}
        } else {
            deleteAllData()
        }
    }
}
