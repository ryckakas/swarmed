package dev.kauneckas.swarmed.notices

import android.app.NotificationManager
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import android.service.notification.StatusBarNotification
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.NOBODY
import dev.kauneckas.swarmed.page.until

/** The notices that a test has Android show of [NOBODY]. */
class NoticesOfNobody(
    private val app: SwarmedApp,
) {
    private val android = app.getSystemService(NotificationManager::class.java)

    /**
     * Lets the app show notices, and waits until it has begun. The test build keeps the permission: to take
     * it back Android would end the app, and the tests.
     */
    fun mayCome() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            InstrumentationRegistry
                .getInstrumentation()
                .uiAutomation
                .grantRuntimePermission(app.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        until("the app has started") { (app.pushes as PushesToNobody).log.isNotEmpty() }
        // Right after that it takes away the notices of all hosts but its own, and tells nobody.
        SystemClock.sleep(1_000)
    }

    fun onScreen(): List<StatusBarNotification> =
        android.activeNotifications.filter { it.tag.orEmpty().startsWith(NOBODY.hashed()) }

    fun allGo() {
        onScreen().forEach { android.cancel(it.tag, it.id) }
        until("they are gone") { onScreen().isEmpty() }
    }
}

/** Brings the app a push as the library does, for the registration that this knows as [token]. */
fun SwarmedApp.isPushed(
    token: String,
    bytes: ByteArray,
) = sendBroadcast(pushFor(token, bytes))

/** The same push, for whoever brings it. */
fun SwarmedApp.pushFor(
    token: String,
    bytes: ByteArray,
): Intent =
    Intent("org.unifiedpush.android.connector.MESSAGE")
        .setPackage(packageName)
        .putExtra("token", token)
        .putExtra("bytesMessage", bytes)
