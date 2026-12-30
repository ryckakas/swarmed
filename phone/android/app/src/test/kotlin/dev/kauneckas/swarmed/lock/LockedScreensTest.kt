package dev.kauneckas.swarmed.lock

import android.content.res.Configuration
import android.graphics.Canvas
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.Looper
import android.view.View
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN
import android.view.inspector.WindowInspector
import androidx.activity.ComponentDialog
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.core.graphics.createBitmap
import androidx.core.view.WindowCompat
import androidx.lifecycle.Lifecycle
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.A_CODE
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.assertOn
import dev.kauneckas.swarmed.hosts.onAndroid
import dev.kauneckas.swarmed.page.Place
import dev.kauneckas.swarmed.page.ScriptedView.Companion.layers
import dev.kauneckas.swarmed.pairing.Scanned
import dev.kauneckas.swarmed.pairing.Step
import dev.kauneckas.swarmed.press
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowBiometricPrompt
import org.robolectric.shadows.ShadowDialog
import java.util.concurrent.TimeUnit

/**
 * What there is to see and to press of the whole app while it is locked, window by window. Before that a
 * host's page was seen, and above it the strip with its name.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class, qualifiers = "notnight")
class LockedScreensTest : ShowsHosts() {
    private val lock get() = compose.app.lock
    private val phone get() = compose.app.locked
    private val scenario get() = compose.activityRule.scenario
    private val own: View get() = compose.activity.window.decorView

    /** The windows above the app's own, the last of which is on top. */
    private val above get() = WindowInspector.getGlobalWindowViews() - own
    private val dusk get() = compose.activity.getColor(R.color.dusk)

    @Before
    fun `a page is seen, and the lock is on`() {
        shows(studio)
        shows(mac)
        draws(mac, colour = "#201828")
        compose.runOnUiThread { lock.turnOn() }
        assertOpen()
    }

    private fun leaves() {
        scenario.moveToState(Lifecycle.State.CREATED)
    }

    private fun isAwayFor(minutes: Long) {
        leaves()
        shadowOf(Looper.getMainLooper()).idleFor(minutes, TimeUnit.MINUTES)
        scenario.moveToState(Lifecycle.State.RESUMED)
    }

    private fun isLocked() {
        isAwayFor(minutes = 6)
        compose.waitForIdle()
        assertClosed()
    }

    private fun proves() {
        provesInTheDialog()
        compose.waitForIdle()
    }

    private fun View.colours(): Set<Int> {
        val drawn = createBitmap(width, height)
        draw(Canvas(drawn))
        val pixels = IntArray(width * height)
        drawn.getPixels(pixels, 0, width, 0, 0, width, height)
        return pixels.toSet()
    }

    private val View.flags get() = (layoutParams as LayoutParams).flags

    private fun assertOpen() {
        compose.waitForIdle()
        assertEquals(emptyList<View>(), above)
        assertEquals(PLUM, corner())
        assertTrue("the strip is written", own.colours().size > 2)
        assertEquals(Place.Seen, page(mac).place)
        assertEquals(0, own.flags and FLAG_SECURE)
    }

    private fun assertClosed() {
        assertOwnIsEmpty()
        assertEquals(1, above.size)
        assertEquals(Place.Behind, page(mac).place)
        assertEquals(NOT_READ_OUT, readOut(mac))
        assertFalse(page(mac).view.isFocusable)
        assertFalse(page(mac).view.isShown)
        compose.onNode(hasText("Mac", substring = true)).assertDoesNotExist()
        assertEquals(1, compose.onAllNodes(isHeading()).fetchSemanticsNodes().size)
    }

    private fun assertOwnIsEmpty() {
        assertEquals("the app's own window", setOf(dusk), own.colours())
        assertEquals("for the assistant", FLAG_SECURE, own.flags and FLAG_SECURE)
    }

    @Test
    fun `the first frame after six minutes away has nothing of the page, nor has any after it`() {
        phone.beside.isHeldUp = true
        compose.mainClock.autoAdvance = false
        isAwayFor(minutes = 6)
        // Nothing of Compose's went on yet.
        assertOwnIsEmpty()
        val (over) = above
        assertTrue("something is written there", over.colours().size > 1)
        repeat(5) {
            compose.mainClock.advanceTimeByFrame()
            assertOwnIsEmpty()
        }
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        assertClosed()
        compose.assertOn("Opening")
        phone.beside.isHeldUp = false
        compose.waitForIdle()
        assertClosed()
        compose.assertOn("Swarmed is locked")
        assertEquals("it is the same window", listOf(over), above)
    }

    @Test
    fun `nor has it anything of the list`() {
        opensList()
        compose.assertOn("Your hosts")
        assertTrue(own.colours().size > 2)
        compose.mainClock.autoAdvance = false
        isAwayFor(minutes = 6)
        assertOwnIsEmpty()
        compose.mainClock.autoAdvance = true
        proves()
        compose.assertOn("Your hosts")
        assertEquals(emptyList<View>(), above)
    }

    @Test
    fun `under five minutes it is as it was, and nobody looks at the key`() {
        val looks = phone.looksAtKey
        for (minutes in listOf(1L, 4L, 5L)) {
            phone.beside.isHeldUp = true
            isAwayFor(minutes)
            assertOpen()
            phone.beside.isHeldUp = false
            assertOpen()
        }
        assertEquals(looks, phone.looksAtKey)
    }

    @Test
    fun `after the proof the page is there as it was`() {
        val pages = web.opened.toList()
        val hellos = page(mac).told.size
        isLocked()
        proves()
        assertOpen()
        assertEquals(pages, web.opened)
        assertTrue(pages.none { it.isClosed })
        assertEquals("it began no second time", hellos, page(mac).told.size)
    }

    @Test
    fun `the lock's window goes only once there is something below it`() {
        isLocked()
        compose.mainClock.autoAdvance = false
        provesInTheDialog()
        assertEquals("nothing is drawn yet", 1, above.size)
        compose.mainClock.advanceTimeByFrame()
        assertTrue("now it is", own.colours().size > 2)
        assertEquals(1, above.size)
        compose.mainClock.advanceTimeByFrame()
        assertEquals("it may not be on the screen", 1, above.size)
        compose.mainClock.autoAdvance = true
        assertOpen()
    }

    @Test
    fun `it stays where the user leaves before that, and is back after a long time`() {
        for (frames in 0..1) {
            isLocked()
            compose.mainClock.autoAdvance = false
            val (over) = above
            provesInTheDialog()
            repeat(frames) { compose.mainClock.advanceTimeByFrame() }
            isAwayFor(minutes = 6)
            assertOwnIsEmpty()
            compose.mainClock.autoAdvance = true
            compose.waitForIdle()
            assertClosed()
            assertEquals(listOf(over), above)
            proves()
            assertOpen()
        }
    }

    @Test
    fun `the lock's window takes all of the screen, the keyboard's place too, and does not move`() {
        isLocked()
        val window = above.single().layoutParams as LayoutParams
        assertEquals(LayoutParams.MATCH_PARENT, window.width)
        assertEquals(LayoutParams.MATCH_PARENT, window.height)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) throw AssertionError("it cannot say")
        assertEquals("beneath the system's bars", 0, window.fitInsetsTypes)
        val ownWindow = own.layoutParams as LayoutParams
        assertEquals(ownWindow.layoutInDisplayCutoutMode, window.layoutInDisplayCutoutMode)
        assertEquals(0, window.windowAnimations)
        assertEquals(0, window.flags and LayoutParams.FLAG_DIM_BEHIND)
        assertEquals(0, window.flags and LayoutParams.FLAG_NOT_FOCUSABLE)
        assertEquals(SOFT_INPUT_STATE_ALWAYS_HIDDEN, window.softInputMode)
        val over = above.single()
        assertEquals(own.width to own.height, over.width to over.height)
    }

    @Test
    fun `the button asks again after a cancel, and says what Android says`() {
        isLocked()
        val words = "No hardware."
        val code = BiometricPrompt.BIOMETRIC_ERROR_HW_UNAVAILABLE
        ShadowBiometricPrompt.authenticateCurrentSessionWithError(code, words)
        shadowOf(Looper.getMainLooper()).idle()
        compose.waitForIdle()
        assertClosed()
        compose.onNode(hasText(words, substring = true)).assertExists()
        compose.press("Unlock")
        compose.onNode(hasText(words, substring = true)).assertDoesNotExist()
        proves()
        assertOpen()
    }

    @Test
    fun `Back leaves the app, and neither the page nor a pairing gets it`() {
        page(mac).says(layers(1))
        compose.waitUntil { takesBack() }
        compose.runOnUiThread { compose.app.pairer.start() }
        isLocked()
        page(mac).told.clear()
        shadowOf(compose.activity).setIsTaskRoot(false)
        val dialog = ShadowDialog.getLatestDialog() as ComponentDialog
        compose.runOnUiThread { dialog.onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
        assertTrue("it leaves", compose.activity.isFinishing)
        assertEquals(LockStands.Asking(), lock.stands.value)
        assertEquals(1, above.size)
        assertSame(Step.Start, compose.app.pairer.step.value)
        assertEquals(emptyList<Pair<Any, String>>(), page(mac).told)
    }

    @Test
    fun `a page that wants Back while the app is locked does not get it, and has it afterwards`() {
        isLocked()
        page(mac).says(layers(1))
        compose.waitForIdle()
        assertFalse(takesBack())
        proves()
        compose.waitUntil { takesBack() }
    }

    @Test
    fun `turned, with larger text and in the dark it stays as it stands, open and closed`() {
        val changes =
            listOf(
                { RuntimeEnvironment.setFontScale(1.5f) },
                { RuntimeEnvironment.setQualifiers("+land") },
                { RuntimeEnvironment.setQualifiers("+night") },
                { RuntimeEnvironment.setQualifiers("+notnight") },
            )
        for (change in changes) {
            changes(change)
            assertOpen()
        }
        isLocked()
        val (over) = above
        for (change in changes) {
            changes(change)
            assertClosed()
            compose.assertOn("Swarmed is locked")
            assertEquals(listOf(over), above)
            assertSignsSuit(over)
        }
        proves()
        assertOpen()
    }

    private fun changes(how: () -> Unit) {
        compose.runOnUiThread {
            how()
            val next = Configuration(compose.activity.resources.configuration)
            compose.activity.onConfigurationChanged(next)
            WindowInspector.getGlobalWindowViews().forEach { it.dispatchConfigurationChanged(next) }
        }
        compose.waitForIdle()
    }

    /** Dark on a light screen, by the window on top, as Android has them. */
    private fun assertSignsSuit(over: View) {
        val now = over.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        val isLight = now == Configuration.UI_MODE_NIGHT_NO
        val window = checkNotNull(ShadowDialog.getLatestDialog().window)
        val signs = WindowCompat.getInsetsController(window, over)
        assertEquals(isLight, signs.isAppearanceLightStatusBars)
        assertEquals(isLight, signs.isAppearanceLightNavigationBars)
    }

    @Test
    fun `an activity that Android makes anew is as locked as the one before`() {
        isLocked()
        val (before) = above
        scenario.recreate()
        compose.waitForIdle()
        assertOwnIsEmpty()
        assertFalse("nothing of the old one is left", before.isAttachedToWindow)
        assertEquals(1, above.size)
        compose.assertOn("Swarmed is locked")
    }

    /** Beside another app on a screen that is split it is only paused, for as long as it is seen. */
    @Test
    fun `beside another app it stays open, and a stop after that counts as any other`() {
        scenario.moveToState(Lifecycle.State.STARTED)
        shadowOf(Looper.getMainLooper()).idleFor(2, TimeUnit.HOURS)
        assertEquals(emptyList<View>(), above)
        assertTrue(lock.inUse.value)
        scenario.moveToState(Lifecycle.State.RESUMED)
        assertOpen()
        isAwayFor(minutes = 4)
        assertOpen()
        isLocked()
    }

    /** [RecentsTest] has it for each Android, and from 13 on nothing says what an activity was told. */
    @Test
    fun `before Android 13 also an open app is secure while the lock is on, and not after that`() {
        onAndroid(32) {
            for (isOn in listOf(false, true, false)) {
                compose.runOnUiThread { lock.switch.turns(isOn) }
                assertEquals("$isOn", if (isOn) FLAG_SECURE else 0, own.flags and FLAG_SECURE)
            }
        }
        assertOpen()
    }

    /** Android's choice of photos does, and the recent apps had the page behind it in their picture. */
    @Test
    fun `where something lies over the open app it is secure, if the lock is on`() {
        for (hasScreenLock in listOf(true, false, true)) {
            phone.hasScreenLock = hasScreenLock
            isAwayFor(minutes = 1)
            for (isOn in listOf(true, false, true)) {
                compose.runOnUiThread { lock.switch.turns(isOn) }
                compose.waitForIdle()
                val said = "a lock on the phone: $hasScreenLock, in the app: $isOn"
                scenario.moveToState(Lifecycle.State.STARTED)
                assertEquals(said, isOn && hasScreenLock, own.flags and FLAG_SECURE != 0)
                scenario.moveToState(Lifecycle.State.RESUMED)
                assertEquals(said, 0, own.flags and FLAG_SECURE)
            }
        }
        scenario.moveToState(Lifecycle.State.STARTED)
        isLocked()
        proves()
        assertOpen()
    }

    /** Any app can open one more of our screens, over its own. */
    @Test
    fun `a second screen of the app stands as the first does`() {
        isLocked()
        val other = Robolectric.buildActivity(MainActivity::class.java).setup()
        val its = other.get().window.decorView
        assertEquals(FLAG_SECURE, its.flags and FLAG_SECURE)
        assertEquals(setOf(dusk), its.colours())
        assertEquals("each has the lock's window above it", 2, (above - its).size)
        proves()
        assertEquals(listOf(its), above)
        assertEquals(0, its.flags and FLAG_SECURE)
        other.pause().stop().destroy()
        assertEquals("nothing of it is left", emptyList<View>(), above)
        assertEquals(PLUM, corner())
    }

    /** Whatever Android does after that call, and in which order. */
    @Test
    fun `an activity is empty as it is made, and has the lock's window once it was started`() {
        leaves()
        shadowOf(Looper.getMainLooper()).idleFor(6, TimeUnit.MINUTES)
        assertEquals("as the user left it", LockStands.Open, lock.stands.value)
        val other = Robolectric.buildActivity(MainActivity::class.java).create()
        val its = other.get()
        val all = its.findViewById<View>(android.R.id.content)
        assertEquals(View.INVISIBLE, all.visibility)
        assertEquals(FLAG_SECURE, its.window.attributes.flags and FLAG_SECURE)
        assertEquals(emptyList<View>(), above)
        val android = InstrumentationRegistry.getInstrumentation()
        android.callActivityOnStart(its)
        assertEquals(1, above.size)
        assertEquals(View.INVISIBLE, all.visibility)
        android.callActivityOnStop(its)
        other.destroy()
        assertEquals(emptyList<View>(), above)
    }

    @Test
    fun `a code that was scanned waits for the proof, and calls nobody before`() {
        val app = compose.app
        compose.runOnUiThread { app.pairer.scan() }
        leaves()
        shadowOf(Looper.getMainLooper()).idleFor(6, TimeUnit.MINUTES)
        app.scanner.says(Scanned.Text(A_CODE))
        scenario.moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
        assertClosed()
        assertEquals(emptyList<String>(), app.hosts.log)
        proves()
        assertEquals(Step.Calling, app.pairer.step.value)
        assertEquals("ready", app.hosts.log.first())
        compose.assertOn("Calling the host")
    }

    @Test
    fun `without a screen lock it is open again`() {
        isLocked()
        phone.hasScreenLock = false
        isAwayFor(minutes = 6)
        assertOpen()
    }
}
