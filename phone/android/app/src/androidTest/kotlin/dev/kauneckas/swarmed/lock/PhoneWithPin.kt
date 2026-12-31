package dev.kauneckas.swarmed.lock

import android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK
import android.accessibilityservice.AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS
import android.app.KeyguardManager
import android.os.Build
import android.os.ParcelFileDescriptor.AutoCloseInputStream
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.page.until

/** The phone itself, with a PIN of the test's: what a user does with it outside of the app. */
internal class PhoneWithPin {
    private val hand = InstrumentationRegistry.getInstrumentation().uiAutomation
    private val keyguard =
        InstrumentationRegistry
            .getInstrumentation()
            .targetContext
            .getSystemService(KeyguardManager::class.java)

    /** Why no test may set a PIN here, or null if one may. */
    fun whyNone(): String? =
        when {
            Build.HARDWARE !in EMULATORS -> "this is no emulator"
            keyguard.isDeviceSecure -> "somebody has set a screen lock"
            else -> null
        }

    fun setsPin() {
        hand.serviceInfo =
            hand.serviceInfo.apply { flags = flags or FLAG_RETRIEVE_INTERACTIVE_WINDOWS }
        runs("locksettings set-pin $PIN")
        until("the phone has a screen lock") { keyguard.isDeviceSecure }
    }

    /** It is awake after that, and has no screen lock, as before. */
    fun losesPin() {
        runs("locksettings clear --old $PIN")
        until("the PIN is gone") { !keyguard.isDeviceSecure }
        runs("input keyevent KEYCODE_WAKEUP")
        runs("wm dismiss-keyguard")
    }

    /** It goes dark, and somebody who knows the PIN unlocks it. */
    fun isUnlocked() {
        runs("input keyevent KEYCODE_SLEEP")
        until("the phone is locked") { keyguard.isDeviceLocked }
        runs("input keyevent KEYCODE_WAKEUP")
        runs("wm dismiss-keyguard")
        until("the locked phone asks for the PIN") { ofAndroid().any { it.isPassword } }
        typesPin()
        until("the phone is unlocked") { !keyguard.isDeviceLocked }
    }

    /** Into Android's dialog with this [title]. */
    fun typesPinInto(title: String) {
        untilAsked(title)
        typesPin()
    }

    fun closesDialog(title: String) {
        untilAsked(title)
        until("the dialog is closed") {
            hand.performGlobalAction(GLOBAL_ACTION_BACK)
            // The first may only close a keyboard. But the dialog takes a moment to go, and another one
            // too early would leave the app.
            (1..A_MOMENT).any {
                SystemClock.sleep(OFTEN)
                !isAsked(title)
            }
        }
    }

    /**
     * What takes the PIN is a field for a password on some Androids, and on others has a button for each
     * number. The title is there a little earlier.
     */
    private fun untilAsked(title: String) =
        until("Android asks: $title") {
            isAsked(title) && ofAndroid().any { it.isPassword || it.text?.toString() == "1" }
        }

    private fun isAsked(title: String) = ofAndroid().any { it.text?.toString() == title }

    private fun typesPin() {
        runs("input text $PIN")
        runs("input keyevent KEYCODE_ENTER")
    }

    private fun ofAndroid() = nodes().filter { it.packageName == ANDROID_S_OWN }

    /** The button that says [words]. */
    fun presses(words: String) {
        val said = nodes().first { it.text?.toString() == words }
        val button = generateSequence(said) { it.parent }.first { it.isClickable }
        check(button.performAction(ACTION_CLICK)) { "$words is not to be pressed" }
    }

    /** All that is written on the screen or read out of it, in every window that there is. */
    fun words(): List<String> =
        nodes().flatMap { listOfNotNull(it.text, it.contentDescription) }.map { it.toString() }

    private fun nodes(): List<AccessibilityNodeInfo> =
        hand.windows.mapNotNull { it.root }.flatMap(::within)

    private fun within(node: AccessibilityNodeInfo): List<AccessibilityNodeInfo> =
        listOf(node) + (0 until node.childCount).mapNotNull(node::getChild).flatMap(::within)

    /** Runs [command] as adb would, and returns once it is done. */
    private fun runs(command: String) {
        AutoCloseInputStream(hand.executeShellCommand(command)).use { it.readBytes() }
    }

    private companion object {
        /** phone/device-test.sh has the same, to take it away where a run breaks off. */
        const val PIN = "1234"
        const val ANDROID_S_OWN = "com.android.systemui"
        const val OFTEN = 50L

        /** So often until another Back. */
        const val A_MOMENT = 60

        /** What the emulators of Android's SDK call themselves, the older ones too. */
        val EMULATORS = setOf("ranchu", "goldfish")
    }
}
