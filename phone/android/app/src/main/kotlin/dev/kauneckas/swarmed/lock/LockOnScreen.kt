package dev.kauneckas.swarmed.lock

import android.view.View
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.launch

/**
 * What the app's [lock] means for one [screen], an activity. While the app is closed:
 *
 * - **The app's own window is empty.** All in it keeps its place and its size, so that a host's page is as
 *   it was afterwards. But it is not drawn, and has neither a touch, the focus, the keyboard nor TalkBack.
 *   It is so by the view that Android has around all of it, and not by what Compose draws: that comes with
 *   the next frame, and this within the call in which the app closes.
 * - **Nobody else gets anything out of it either** ([keepsToItself]).
 * - **Any other window that the app has open is as empty for everybody** ([setsOthers]), and that from when
 *   the user leaves: whether the app is still open is known only once they are back. What a page opens
 *   just after that follows ([hidesWhatOpensBehind]).
 * - **The lock's screen lies over it, in a window of its own** ([LockWindow]). Where Android does not open
 *   that, the other three hold all the same.
 *
 * As the app opens, the lock's window goes only once there is something below it.
 */
internal class LockOnScreen(
    private val screen: ComponentActivity,
    private val lock: AppLock,
    /** What the lock's window shows while the app stands like that, which is never open. */
    private val shows: @Composable (LockStands) -> Unit,
) {
    /** Whether the app's own window is to have the app's own screens in it. */
    var isOpen by mutableStateOf(false)
        private set
    private var closedAs by mutableStateOf<LockStands>(LockStands.Looking)
    private var over by mutableStateOf<LockWindow?>(null)

    init {
        hides()
        screen.lifecycleScope.launch { lock.switch.hidesPicture.collect { hides() } }
        screen.lifecycleScope.launch {
            // Not behind, where the lock stands as it did when the user left.
            screen.repeatOnLifecycle(Lifecycle.State.STARTED) { lock.stands.collect(::stands) }
        }
        screen.lifecycle.addObserver(
            object : DefaultLifecycleObserver {
                override fun onResume(owner: LifecycleOwner) = hides()

                override fun onPause(owner: LifecycleOwner) = hides()

                override fun onDestroy(owner: LifecycleOwner) {
                    over?.goes()
                }
            },
        )
    }

    /** The screen comes before the user, and the lock was told so. */
    fun comes() = stands(lock.stands.value)

    private fun stands(now: LockStands) {
        isOpen = now == LockStands.Open
        hides()
        if (!isOpen) {
            closedAs = now
            val window = over ?: LockWindow(screen) { shows(closedAs) }.also { over = it }
            window.opens()
        }
        // Last, as the two above have to hold whatever comes of it.
        screen.windowManager.setsOthers(hidden = !isOpen, secure = !isOpen)
    }

    /** The screen is behind, and the lock was told so. */
    fun leaves() {
        if (lock.isInFront.value) return
        screen.windowManager.setsOthers(hidden = true, secure = !isOpen)
        // Not the screen's own, which would keep it.
        lock.hidesWhatOpensBehind(screen.application.getSystemService(WindowManager::class.java))
    }

    private fun hides() {
        val all = screen.findViewById<View>(android.R.id.content)
        all.visibility = if (isOpen) View.VISIBLE else View.INVISIBLE
        screen.keepsToItself(
            isClosed = !isOpen,
            hidesPicture = lock.switch.hidesPicture.value,
            isOnTop = screen.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED),
        )
    }

    /** To be beside the app's own screens, in the same window: by its frames it tells when they are there. */
    @Composable
    fun GoesOnceTheyAreDrawn() {
        val window = over?.takeIf { isOpen } ?: return
        LaunchedEffect(window) {
            // One in which they are drawn, and one until that is on the screen. If the app closes again
            // before that, this ends and the window stays.
            repeat(2) { withFrameNanos {} }
            window.goes()
            over = null
        }
    }
}
