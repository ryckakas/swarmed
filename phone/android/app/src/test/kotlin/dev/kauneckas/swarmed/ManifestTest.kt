package dev.kauneckas.swarmed

import android.Manifest
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.ComponentInfo
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.ProviderInfo
import android.content.pm.ServiceInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.xmlpull.v1.XmlPullParser

/**
 * What the app asks Android for and what it is made of, with all that its libraries add. Each list is
 * whole, so that a library that brings more is noticed, and somebody decides whether it may.
 */
@RunWith(RobolectricTestRunner::class)
class ManifestTest {
    private val app: Context = RuntimeEnvironment.getApplication()
    private val authority = "${app.packageName}.photos"

    @Test
    fun `asks for the network, its lock and notices, the only one that the user is asked about`() {
        val asked = declared(PackageManager.GET_PERMISSIONS).requestedPermissions.orEmpty().toSet()
        val expected =
            setOf(
                Manifest.permission.INTERNET,
                // The app says when the phone is offline, and tries at once when a network comes.
                // Google's code scanner asks for it too, for when it sends its usage figures.
                Manifest.permission.ACCESS_NETWORK_STATE,
                // For the app lock. Android gives it by itself, and asks the user nothing.
                Manifest.permission.USE_BIOMETRIC,
                // By its word, since Android 12 and older have no name for it, and ask nothing.
                "android.permission.POST_NOTIFICATIONS",
                // The push library's, to keep the phone awake until a push is dealt with.
                Manifest.permission.WAKE_LOCK,
                // androidx's, by which only the app itself reaches a receiver that it registers.
                "${app.packageName}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
            )
        assertEquals(expected, asked)
    }

    /**
     * MlKitInitProvider is not among them: it would start Google's library with the app. Nor is what the
     * push library has for other apps that deliver pushes.
     */
    @Test
    fun `is made of its screen, its notices and what androidx, Google's scanner and pushes need`() {
        val expected =
            setOf(
                MAIN,
                "androidx.profileinstaller.ProfileInstallReceiver",
                "androidx.startup.InitializationProvider",
                "$TRANSPORT.backends.TransportBackendDiscovery",
                "$TRANSPORT.scheduling.jobscheduling.AlarmManagerSchedulerBroadcastReceiver",
                "$TRANSPORT.scheduling.jobscheduling.JobInfoSchedulerService",
                "com.google.android.gms.common.api.GoogleApiActivity",
                "com.google.mlkit.common.internal.MlKitComponentDiscoveryService",
                "com.google.mlkit.vision.codescanner.internal.GmsBarcodeScanningDelegateActivity",
                "$DISTRIBUTOR.UnifiedPushReceiver",
                "$NOTICES.AddressJob",
                "$NOTICES.NoticeTapped",
                "$NOTICES.PushReceiver",
                PUSHES,
                PHOTOS,
            )
        assertEquals(expected, components().map { it.name }.toSet())
    }

    @Test
    fun `no other app reaches anything but the one screen, and Google alone brings pushes`() {
        val open = components().filter { it.exported }.associate { it.name to permission(it) }
        val expected =
            mapOf(
                MAIN to null,
                // For adb and Android's own tools: no app that somebody installs gets DUMP.
                "androidx.profileinstaller.ProfileInstallReceiver" to Manifest.permission.DUMP,
                // Only Google Play services have it.
                PUSHES to "com.google.android.c2dm.permission.SEND",
            )
        assertEquals(expected, open)
    }

    /**
     * Any app could reach it, with a push or an address that is made up, and it would bring each push to a
     * service that the app does not have. PushReceiver is in its place, which no other app reaches.
     */
    @Test
    fun `the push library's own receiver is gone`() {
        val its = "org.unifiedpush.android.connector.internal.MessagingReceiverImpl"
        assertEquals("the library calls it so", its, Class.forName(its).name)
        assertFalse(its in components().map { it.name })
        assertTrue("$NOTICES.PushReceiver" in components().map { it.name })
    }

    /** Another app that delivers pushes is among none of them, so that none is ever sent the app's. */
    @Test
    fun `the only other app that it looks for on the phone is Google Play services`() {
        val manifest = app.assets.openXmlResourceParser("AndroidManifest.xml")
        val within =
            generateSequence { manifest.next().takeIf { it != XmlPullParser.END_DOCUMENT } }
                .filter { it == XmlPullParser.START_TAG }
                .map { manifest.name to manifest.getAttributeValue(ANDROID, "name") }
                .dropWhile { (tag, _) -> tag != "queries" }
                .drop(1)
                .takeWhile { (tag, _) -> tag == "package" || tag == "intent" || tag == "provider" }
                .toList()
        assertEquals(listOf("package" to "com.google.android.gms"), within)
    }

    /** Whoever is given one of its addresses may use that one, and nobody reaches it otherwise. */
    @Test
    fun `a camera app can be led to the folder for its pictures, and to no other`() {
        val provider = checkNotNull(app.packageManager.resolveContentProvider(authority, META))
        assertEquals(PHOTOS, provider.name)
        assertFalse(provider.exported)
        assertTrue(provider.grantUriPermissions)
        val paths = provider.loadXmlMetaData(app.packageManager, PATHS)
        val folders =
            generateSequence { paths.next().takeIf { it != XmlPullParser.END_DOCUMENT } }
                .filter { it == XmlPullParser.START_TAG && paths.name != "paths" }
                .map { "${paths.name} ${paths.getAttributeValue(null, "path")}" }
                .toList()
        assertEquals(listOf("cache-path camera"), folders)
    }

    @Test
    fun `the launcher opens the screen, and no link does`() {
        val filters =
            shadowOf(app.packageManager).getIntentFiltersForActivity(ComponentName(app, MAIN))
        val filter = filters.single()
        assertEquals(listOf(Intent.ACTION_MAIN), filter.actionsIterator().asSequence().toList())
        assertEquals(
            listOf(Intent.CATEGORY_LAUNCHER),
            filter.categoriesIterator().asSequence().toList(),
        )
        assertEquals(0, filter.countDataSchemes())
        assertEquals(0, filter.countDataTypes())
    }

    /** What a page has in it is gone with its WebView, and that with the activity it is on. */
    @Test
    fun `the screen stays as it is, whatever changes about the phone`() {
        val screen = app.packageManager.getActivityInfo(ComponentName(app, MAIN), 0)
        val all =
            listOf(
                ActivityInfo.CONFIG_COLOR_MODE,
                ActivityInfo.CONFIG_DENSITY,
                ActivityInfo.CONFIG_FONT_SCALE,
                FONT_WEIGHT,
                ActivityInfo.CONFIG_KEYBOARD,
                ActivityInfo.CONFIG_KEYBOARD_HIDDEN,
                ActivityInfo.CONFIG_LAYOUT_DIRECTION,
                ActivityInfo.CONFIG_LOCALE,
                ActivityInfo.CONFIG_NAVIGATION,
                ActivityInfo.CONFIG_ORIENTATION,
                ActivityInfo.CONFIG_SCREEN_LAYOUT,
                ActivityInfo.CONFIG_SCREEN_SIZE,
                ActivityInfo.CONFIG_SMALLEST_SCREEN_SIZE,
                ActivityInfo.CONFIG_TOUCHSCREEN,
                ActivityInfo.CONFIG_UI_MODE,
            )
        val handled = all.filter { screen.configChanges and it != 0 }
        assertEquals(all, handled)
    }

    @Test
    fun `the screen that is open goes on, whatever else opens the app`() {
        val screen = app.packageManager.getActivityInfo(ComponentName(app, MAIN), 0)
        assertEquals(ActivityInfo.LAUNCH_SINGLE_TOP, screen.launchMode)
    }

    @Test
    fun `WebView tells Google neither the addresses it opens nor how it is used`() {
        val told =
            app.packageManager
                .getApplicationInfo(app.packageName, PackageManager.GET_META_DATA)
                .metaData
        // Each is asked for with the other answer in case it is not there.
        assertFalse(told.getBoolean("android.webkit.WebView.EnableSafeBrowsing", true))
        assertTrue(told.getBoolean("android.webkit.WebView.MetricsOptOut", false))
    }

    private fun components(): List<ComponentInfo> {
        val all =
            declared(
                PackageManager.GET_ACTIVITIES or PackageManager.GET_SERVICES or
                    PackageManager.GET_RECEIVERS or PackageManager.GET_PROVIDERS or
                    PackageManager.MATCH_DISABLED_COMPONENTS,
            )
        return listOf<Array<out ComponentInfo>?>(
            all.activities,
            all.services,
            all.receivers,
            all.providers,
        ).flatMap { it.orEmpty().toList() }
    }

    private fun permission(component: ComponentInfo): String? =
        when (component) {
            is ActivityInfo -> component.permission
            is ServiceInfo -> component.permission
            is ProviderInfo -> component.readPermission
            else -> null
        }

    private fun declared(what: Int): PackageInfo =
        app.packageManager.getPackageInfo(app.packageName, what)

    private companion object {
        /** As `ActivityInfo` has it since Android 12: the user has all text made bolder. */
        const val FONT_WEIGHT = 0x10000000
        const val MAIN = "dev.kauneckas.swarmed.MainActivity"
        const val PHOTOS = "dev.kauneckas.swarmed.page.TakenPhotosProvider"
        const val NOTICES = "dev.kauneckas.swarmed.notices"
        const val ANDROID = "http://schemas.android.com/apk/res/android"
        const val PATHS = "android.support.FILE_PROVIDER_PATHS"
        const val META = PackageManager.GET_META_DATA
        const val TRANSPORT = "com.google.android.datatransport.runtime"
        const val DISTRIBUTOR = "org.unifiedpush.android.embedded_fcm_distributor.impl"
        const val PUSHES = "$DISTRIBUTOR.FirebaseReceiver"
    }
}
