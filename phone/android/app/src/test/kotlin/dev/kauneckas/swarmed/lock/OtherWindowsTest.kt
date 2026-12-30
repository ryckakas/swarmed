package dev.kauneckas.swarmed.lock

import android.app.AlertDialog
import android.app.Dialog
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.widget.PopupWindow
import android.widget.TextView
import androidx.lifecycle.Lifecycle
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.onAndroid
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import java.util.concurrent.TimeUnit

/**
 * What nobody gets out of the windows that were open beside the app's own as it closed. The choices of a
 * page's list are in one, and the phone's assistant got them, though the lock's screen lay over them.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class OtherWindowsTest : ShowsHosts() {
    private val phone get() = compose.app.locked
    private val scenario get() = compose.activityRule.scenario
    private val own: View get() = compose.activity.window.decorView
    private val View.isSecure get() = (layoutParams as LayoutParams).flags and FLAG_SECURE != 0
    private val List<View>.areSecure get() = map { it.isSecure }
    private val Dialog.view get() = checkNotNull(window).decorView

    @Before
    fun `the lock is on`() {
        shows(studio)
        compose.runOnUiThread { compose.app.lock.turnOn() }
        compose.waitForIdle()
    }

    private fun choices(isSecure: Boolean = false): Dialog =
        compose.runOnUiThread {
            val asks = AlertDialog.Builder(compose.activity)
            val dialog = asks.setItems(arrayOf("Red"), null).create()
            if (isSecure) dialog.window?.addFlags(FLAG_SECURE)
            dialog.apply { show() }
        }

    private fun toolbar(): View =
        compose.runOnUiThread {
            val copy = TextView(compose.activity)
            PopupWindow(copy, 90, 40).showAtLocation(own, 0, 0, 0)
            copy.rootView
        }

    private fun isAway() {
        scenario.moveToState(Lifecycle.State.CREATED)
        shadowOf(Looper.getMainLooper()).idleFor(6, TimeUnit.MINUTES)
    }

    /** The user is back, and nothing went on yet but that. */
    private fun isLocked() {
        isAway()
        compose.mainClock.autoAdvance = false
        phone.beside.isHeldUp = true
        scenario.moveToState(Lifecycle.State.RESUMED)
        assertEquals(LockStands.Looking, compose.app.lock.stands.value)
    }

    private fun proves() {
        phone.beside.isHeldUp = false
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        provesInTheDialog()
        compose.waitForIdle()
        assertEquals(LockStands.Open, compose.app.lock.stands.value)
    }

    /** One more screen of the app, as any app can open it, after a long time in which nobody had the app. */
    private fun another(): ActivityController<MainActivity> {
        isAway()
        phone.beside.isHeldUp = true
        return Robolectric.buildActivity(MainActivity::class.java).setup().also {
            assertEquals(LockStands.Looking, compose.app.lock.stands.value)
        }
    }

    @Test
    fun `each is secure from the call on in which the app closes, and as before after the proof`() {
        val windows = listOf(choices().view, toolbar())
        assertEquals(listOf(false, false), windows.areSecure)
        repeat(2) {
            isLocked()
            assertEquals(listOf(true, true), windows.areSecure)
            proves()
            assertEquals(listOf(false, false), windows.areSecure)
        }
    }

    @Test
    fun `one that was secure by itself still is after the proof`() {
        val window = choices(isSecure = true).view
        repeat(2) {
            isLocked()
            assertTrue(window.isSecure)
            proves()
            assertTrue(window.isSecure)
        }
    }

    @Test
    fun `one that goes while the app is closed breaks nothing`() {
        val goes = choices()
        val stays = choices().view
        isLocked()
        compose.runOnUiThread { goes.dismiss() }
        proves()
        assertFalse(goes.view.isAttachedToWindow)
        assertFalse(stays.isSecure)
        isLocked()
        assertTrue(stays.isSecure)
    }

    /** Between the look at what there is and the change. */
    @Test
    fun `nor does one that Android takes away in that moment, as the app closes and as it opens`() {
        for (isClosed in listOf(true, false)) {
            val goes = choices()
            val stays = choices().view
            val android = compose.activity.windowManager
            val takesAway =
                object : WindowManager by android {
                    override fun updateViewLayout(
                        view: View,
                        params: ViewGroup.LayoutParams,
                    ) {
                        if (view === goes.view) goes.dismiss()
                        android.updateViewLayout(view, params)
                    }
                }
            compose.runOnUiThread {
                if (!isClosed) android.restKeepsToItself(isClosed = true)
                assertEquals(!isClosed, stays.isSecure)
                takesAway.restKeepsToItself(isClosed)
            }
            assertFalse("it was gone", goes.isShowing)
            assertEquals(isClosed, stays.isSecure)
        }
    }

    @Test
    fun `a screen that is behind another one is as secure, and as before after the proof`() {
        val window = choices().view
        val other = another()
        assertEquals(listOf(true, true), listOf(own, window).areSecure)
        proves()
        val its = other.get().window.decorView
        assertEquals(listOf(false, false, false), listOf(own, window, its).areSecure)
        other.pause().stop().destroy()
    }

    /**
     * The user gives the phone a screen lock meanwhile, so the recent apps are to show no picture. The app
     * learns of it only once it is closed, and all windows are secure.
     */
    @Test
    fun `what a screen has reasons of its own for stays after the proof`() {
        onAndroid(32) {
            phone.hasScreenLock = false
            isAway()
            scenario.moveToState(Lifecycle.State.RESUMED)
            compose.waitForIdle()
            assertFalse(own.isSecure)
            phone.hasScreenLock = true
            val other = another()
            assertTrue(own.isSecure)
            proves()
            assertTrue(own.isSecure)
            other.pause().stop().destroy()
        }
    }
}
