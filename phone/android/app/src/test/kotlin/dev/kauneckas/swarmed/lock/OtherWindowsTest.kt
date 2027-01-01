package dev.kauneckas.swarmed.lock

import android.app.AlertDialog
import android.app.Dialog
import android.content.Intent
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import android.view.inspector.WindowInspector
import android.widget.PopupWindow
import android.widget.TextView
import androidx.core.view.isVisible
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.ShowsHosts
import dev.kauneckas.swarmed.app
import dev.kauneckas.swarmed.hosts.onAndroid
import dev.kauneckas.swarmed.share.Others
import dev.kauneckas.swarmed.share.ShareReceived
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
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * What nobody gets out of the windows that were open beside the app's own as the user left.
 *
 * - The choices of a page's list are in one. The phone's assistant got them, though the lock's screen lay
 *   over them.
 * - A page's date is in another. After a long time away it was seen for more than half a second, before the
 *   lock's screen lay over it: Android draws all but the app's own window as soon as the user is back.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = ScriptedApp::class)
class OtherWindowsTest : ShowsHosts() {
    private val phone get() = compose.app.locked
    private val scenario get() = compose.activityRule.scenario
    private val own: View get() = compose.activity.window.decorView
    private val View.isSecure get() = (layoutParams as LayoutParams).flags and FLAG_SECURE != 0
    private val List<View>.areSecure get() = map { it.isSecure }
    private val List<View>.areSeen get() = map { it.isVisible }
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

    private fun leaves() {
        scenario.moveToState(Lifecycle.State.CREATED)
    }

    private fun isBack() {
        scenario.moveToState(Lifecycle.State.RESUMED)
    }

    private fun isAway() {
        leaves()
        passes(6, TimeUnit.MINUTES)
    }

    private fun passes(
        time: Long,
        unit: TimeUnit = TimeUnit.SECONDS,
    ) = shadowOf(Looper.getMainLooper()).idleFor(time, unit)

    /** As a page does by itself for some seconds after a touch. */
    private fun opensJustAfter(): View {
        passes(2)
        return choices().view.also { assertTrue(it.isVisible) }
    }

    /** The user is back, and nothing went on yet but that. */
    private fun isLocked() {
        isAway()
        compose.mainClock.autoAdvance = false
        phone.beside.isHeldUp = true
        isBack()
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

    /**
     * What [seen] says at the end of the very call in which Android tells a screen that it starts, for each
     * time. What is right only later than that can be a picture too late.
     */
    private fun <T> asItStarts(seen: () -> T): List<T> {
        val all = mutableListOf<T>()
        val hears =
            object : DefaultLifecycleObserver {
                override fun onStart(owner: LifecycleOwner) {
                    all += seen()
                }
            }
        compose.runOnUiThread { compose.activity.lifecycle.addObserver(hears) }
        // It hears of the start that was already, too.
        return all.also { it.clear() }
    }

    @Test
    fun `each is hidden once the user left, and there in the call in which they are soon back`() {
        val windows = listOf(choices().view, toolbar())
        val asItStarts = asItStarts { windows.areSeen }
        compose.mainClock.autoAdvance = false
        repeat(2) {
            leaves()
            assertEquals(listOf(false, false), windows.areSeen)
            assertEquals("the recent apps may show it", listOf(false, false), windows.areSecure)
            isBack()
        }
        assertEquals(List(2) { listOf(true, true) }, asItStarts)
    }

    @Test
    fun `after a long time none is there in any frame before the proof, and each is after it`() {
        val windows = listOf(choices().view, toolbar())
        val asItStarts = asItStarts { windows.areSeen }
        repeat(2) {
            isLocked()
            repeat(5) {
                compose.mainClock.advanceTimeByFrame()
                assertEquals(listOf(false, false), windows.areSeen)
            }
            proves()
            assertEquals(listOf(true, true), windows.areSeen)
        }
        assertEquals(List(2) { listOf(false, false) }, asItStarts)
    }

    @Test
    fun `one that opens while the user is away is hidden as the app closes`() {
        isAway()
        val window = choices().view
        phone.beside.isHeldUp = true
        isBack()
        assertFalse(window.isVisible)
        proves()
        assertTrue(window.isVisible)
    }

    @Test
    fun `one that opens just after the user left is hidden long before they are back`() {
        leaves()
        val window = opensJustAfter()
        passes(6)
        assertFalse(window.isVisible)
        val asItStarts = asItStarts { window.isVisible }
        isLocked()
        assertEquals(listOf(false), asItStarts)
        assertTrue(window.isSecure)
        proves()
        assertTrue(window.isVisible)
    }

    @Test
    fun `it is there for a user who is back by then, and stays`() {
        leaves()
        val window = opensJustAfter()
        passes(1)
        isBack()
        assertTrue(window.isVisible)
        passes(20)
        assertTrue(window.isVisible)
    }

    @Test
    fun `it is there also where another screen of the app is before the user by then`() {
        leaves()
        val window = opensJustAfter()
        val other = Robolectric.buildActivity(MainActivity::class.java).setup()
        passes(20)
        assertTrue(window.isVisible)
        other.pause().stop().destroy()
    }

    @Test
    fun `it is hidden also where the screen that left last is gone by then`() {
        val other = Robolectric.buildActivity(MainActivity::class.java).setup()
        leaves()
        other.pause().stop().destroy()
        val window = opensJustAfter()
        passes(6)
        assertFalse(window.isVisible)
    }

    /** Nobody gets it out of the app then, no more than what was open before. */
    @Test
    fun `it is secure as well where the app was closed as the user left`() {
        isLocked()
        leaves()
        val window = opensJustAfter()
        assertFalse(window.isSecure)
        passes(6)
        assertTrue(window.isSecure)
        assertFalse(window.isVisible)
    }

    @Test
    fun `one that is hidden by itself still is after a short time and after the proof`() {
        val before = choices().view
        val meanwhile = choices()
        val own = listOf(View.INVISIBLE, View.GONE)
        val visibilities = { listOf(before.visibility, meanwhile.view.visibility) }
        compose.runOnUiThread { before.visibility = View.INVISIBLE }
        leaves()
        compose.runOnUiThread { meanwhile.hide() }
        isBack()
        assertEquals(own, visibilities())
        isLocked()
        proves()
        assertEquals(own, visibilities())
    }

    @Test
    fun `a screen that goes behind another one hides nothing, and the last one hides all`() {
        val window = choices().view
        val other = Robolectric.buildActivity(MainActivity::class.java).setup()
        leaves()
        assertTrue(window.isVisible)
        other.pause().stop()
        assertFalse(window.isVisible)
        other.restart().start().resume()
        assertTrue(window.isVisible)
        other.pause().stop().destroy()
    }

    /** It has to be there with the first frame, as it covers the rest. */
    @Test
    fun `the lock's own window is never hidden, and always secure`() {
        val window = choices().view
        isLocked()
        val (locks) = WindowInspector.getGlobalWindowViews() - own - window
        assertTrue(locks.isVisible && locks.isSecure)
        val asItStarts = asItStarts { locks.isVisible }
        repeat(2) {
            leaves()
            assertTrue(locks.isVisible && locks.isSecure)
            isBack()
        }
        assertEquals(listOf(true, true), asItStarts)
        assertFalse(window.isVisible)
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
                if (!isClosed) android.setsOthers(hidden = true, secure = true)
                assertEquals(!isClosed, stays.isSecure)
                takesAway.setsOthers(hidden = isClosed, secure = isClosed)
            }
            assertFalse("it was gone", goes.isShowing)
            assertEquals(isClosed, stays.isSecure)
            assertEquals(!isClosed, stays.isVisible)
        }
    }

    @Test
    fun `a screen that is behind another one is as secure, and as before once it is on top`() {
        val window = choices().view
        val other = another()
        assertEquals(listOf(true, true), listOf(own, window).areSecure)
        proves()
        val its = other.get().window.decorView
        assertTrue(own.isSecure)
        assertEquals(listOf(false, false), listOf(window, its).areSecure)
        other.pause().stop().destroy()
        isBack()
        assertFalse(own.isSecure)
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
            isBack()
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

    /** The screen that takes in what another app shares, while an image comes that ends with [goesOn]. */
    private fun takesIn(goesOn: CountDownLatch): ActivityController<ShareReceived> {
        val others = Others(compose.activity.cacheDir)
        val slow =
            others.shares("slow") {
                goesOn.await()
                null
            }
        val sent = Intent(Intent.ACTION_SEND).setType("image/png")
        sent.putExtra(Intent.EXTRA_STREAM, slow)
        return Robolectric.buildActivity(ShareReceived::class.java, sent).setup()
    }

    /** It is behind no lock and says nothing of a host. The user would wait there with nothing to see. */
    @Test
    fun `the screen that takes in a share is seen while the app is closed, and opens nothing`() {
        val window = choices().view
        isAway()
        val goesOn = CountDownLatch(1)
        val takesIn = takesIn(goesOn)
        val its = takesIn.get().window.decorView
        assertEquals(listOf(true, false), listOf(its, window).areSeen)
        phone.beside.isHeldUp = true
        isBack()
        assertEquals(LockStands.Looking, compose.app.lock.stands.value)
        assertEquals(listOf(true, false), listOf(its, window).areSeen)
        assertEquals("harmless", listOf(true, true), listOf(its, window).areSecure)
        proves()
        assertEquals(listOf(false, false), listOf(its, window).areSecure)
        goesOn.countDown()
        takesIn.pause().stop().destroy()
    }
}
