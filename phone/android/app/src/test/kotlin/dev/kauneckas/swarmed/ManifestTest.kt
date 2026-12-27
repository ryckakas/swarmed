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
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf

/**
 * What the app asks Android for and what it is made of, with all that its libraries add. Each list is
 * whole, so that a library that brings more is noticed, and somebody decides whether it may.
 */
@RunWith(RobolectricTestRunner::class)
class ManifestTest {
    private val app: Context = RuntimeEnvironment.getApplication()

    @Test
    fun `asks for the network and for nothing that the user would be asked about`() {
        val asked = declared(PackageManager.GET_PERMISSIONS).requestedPermissions.orEmpty().toSet()
        val expected =
            setOf(
                Manifest.permission.INTERNET,
                // Google's code scanner brings it, to send its usage figures only when there is a
                // network. The app itself has no use for it before it watches the network.
                Manifest.permission.ACCESS_NETWORK_STATE,
                // androidx's, by which only the app itself reaches a receiver that it registers.
                "${app.packageName}.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
            )
        assertEquals(expected, asked)
    }

    /** MlKitInitProvider is not among them: it would start Google's library with the app. */
    @Test
    fun `is made of its one screen and of what androidx and Google's code scanner need`() {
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
            )
        assertEquals(expected, components().map { it.name }.toSet())
    }

    @Test
    fun `no other app reaches anything but the one screen`() {
        val open = components().filter { it.exported }.associate { it.name to permission(it) }
        val expected =
            mapOf(
                MAIN to null,
                // For adb and Android's own tools: no app that somebody installs gets DUMP.
                "androidx.profileinstaller.ProfileInstallReceiver" to Manifest.permission.DUMP,
            )
        assertEquals(expected, open)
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
        const val MAIN = "dev.kauneckas.swarmed.MainActivity"
        const val TRANSPORT = "com.google.android.datatransport.runtime"
    }
}
