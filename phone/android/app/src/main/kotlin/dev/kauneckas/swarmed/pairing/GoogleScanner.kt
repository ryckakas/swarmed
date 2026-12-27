package dev.kauneckas.swarmed.pairing

import android.content.Context
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.moduleinstall.ModuleInstall
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest
import com.google.android.gms.tasks.Task
import com.google.mlkit.common.MlKit
import com.google.mlkit.common.MlKitException
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

/**
 * Google's code scanner: a screen of Play services', with the camera's permission there, so that the
 * app itself needs none. It gives the app what the code says, and nothing of the picture.
 *
 * **Nothing of Google's library runs before the first scan.** The library would start itself with
 * the app, by a provider that AndroidManifest.xml takes out. There is one of these for each process,
 * since the library may be started only once.
 */
internal class GoogleScanner(
    private val context: Context,
) : CodeScanner {
    private val scanner by lazy {
        MlKit.initialize(context)
        // Without auto zoom, for which Google's library sends more figures: a code is scanned from a
        // screen close by.
        GmsBarcodeScanning.getClient(
            context,
            GmsBarcodeScannerOptions
                .Builder()
                .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
                .build(),
        )
    }

    override suspend fun scan(): Scanned =
        when (GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(context)) {
            ConnectionResult.SUCCESS -> scanner.startScan().ended().scanned()
            ConnectionResult.SERVICE_UPDATING -> Scanned.NotThere
            else -> Scanned.NoPlayServices
        }

    override suspend fun fetch() {
        val request = ModuleInstallRequest.newBuilder().addApi(scanner).build()
        // Whether it was asked for shows by whether it comes.
        ModuleInstall.getClient(context).installModules(request).ended()
    }
}

/** Waits until the task has ended, however it did. */
private suspend fun <T> Task<T>.ended(): Task<T> =
    suspendCancellableCoroutine { waiting ->
        addOnCompleteListener { waiting.resume(it) }
    }

private fun Task<Barcode>.scanned(): Scanned =
    when {
        isCanceled -> Scanned.GivenUp

        // A code that holds no text is none of a host's.
        isSuccessful -> Scanned.Text(result.rawValue.orEmpty())

        else -> scannedAfter(exception)
    }

/** What it means that a scan failed with [error]. */
internal fun scannedAfter(error: Exception?): Scanned =
    when (error) {
        is MlKitException -> {
            when (error.errorCode) {
                MlKitException.CODE_SCANNER_UNAVAILABLE -> {
                    Scanned.NotThere
                }

                // The camera's own button to close it says the first. The phone's Back says the
                // second, though nothing is wrong: Google has no other word for it.
                MlKitException.CODE_SCANNER_CANCELLED, MlKitException.INTERNAL -> {
                    Scanned.GivenUp
                }

                MlKitException.CODE_SCANNER_CAMERA_PERMISSION_NOT_GRANTED -> {
                    Scanned.NoCamera
                }

                MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD -> {
                    Scanned.NoPlayServices
                }

                else -> {
                    Scanned.Failed(error.errorCode)
                }
            }
        }

        is ApiException -> {
            when (error.statusCode) {
                CommonStatusCodes.API_NOT_CONNECTED -> Scanned.NoPlayServices
                else -> Scanned.Failed(error.statusCode)
            }
        }

        else -> {
            Scanned.Failed(MlKitException.UNKNOWN)
        }
    }
