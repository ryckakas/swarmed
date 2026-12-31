package dev.kauneckas.swarmed.lock

import android.app.KeyguardManager
import android.content.Context
import android.os.SystemClock
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/** How the app stands to whoever holds the phone. */
internal sealed interface LockStands {
    data object Open : LockStands

    /** Closed. Whether it has to ask is known in a moment. */
    data object Looking : LockStands

    /** Closed until the user proves who they are. */
    data class Asking(
        /** Why Android could not ask the last time, in its own words, if there are any. */
        val says: String? = null,
    ) : LockStands
}

/**
 * The app's lock: whether whoever holds the phone may see and use the app. [decide] has the rule, and
 * this what it goes by.
 *
 * - **It holds only for the app in front.** How it stands is decided anew in [comes], and is right as
 *   that returns: the first picture goes by it. Until the next [comes] it stays as it was, so nothing
 *   may go by [stands] while the app is behind. Whatever does more than draw goes by [inUse].
 * - **What it has to ask the disk and Android it asks beside the main thread,** and closes the app until
 *   it knows. After [LONGEST_LOOK] it asks the user instead. What Android says later changes nothing.
 *   The switch is read to its end, and counts from when it is there: at the next press or answer.
 * - **"Last open" is one time:** when the app left the front while it was open, or when there was a proof
 *   last. So a proof that comes before the app is back in front opens it as it comes.
 * - **It opens the dialog by itself once in each visit.** After that only the button does, so nothing
 *   goes round and round. The app also leaves the front where Android puts a screen of its own over it
 *   to ask, and coming back from there is no new visit.
 * - **After [COUNTS_FOR] out of sight it always is one.** What was asked before counts for nothing
 *   then, not even to turn the lock off: somebody else may hold the phone by now.
 * - **Nobody is locked out for good.** The button ends whatever is open and begins anew, whether or not
 *   Android ever answered. Where Android could not ask, the app looks once more whether there is a
 *   screen lock at all.
 *
 * It is for Android's main thread, and [scope] is there.
 */
class AppLock internal constructor(
    internal val switch: LockSwitch,
    private val key: () -> KeySays,
    /** Whether the phone has a screen lock, or null where Android does not say. */
    private val screenLock: () -> Boolean?,
    /** By the clock that runs on while the phone sleeps. */
    private val clock: () -> Duration,
    private val beside: CoroutineDispatcher,
    /** It lives as long as the app does. */
    internal val scope: CoroutineScope,
) {
    /** What is known since the user came. */
    private class Visit {
        /** The app stays open for as long as it is in front, whatever is found out meanwhile. */
        var isOpen = false
        var hasScreenLock: Boolean? = null
        var key: KeySays? = null
        var wasAsked = false
        var says: String? = null

        /**
         * They are back from Android's own screen. A key that was made anew has the app ask for the whole
         * visit: by now it may be usable, by an unlock from before it was made.
         */
        fun goesOn() {
            isOpen = false
            hasScreenLock = null
            key = key.takeIf { it == KeySays.MadeAnew }
        }
    }

    private val now = MutableStateFlow<LockStands>(LockStands.Looking)
    private val front = MutableStateFlow(false)
    private val used = MutableStateFlow(false)
    private val dialog = OneDialog()
    private var visit = Visit()

    /** More than one where another app opened a second one of our screens. */
    private var screens = 0
    private var asks: Asks? = null
    private var look: Job? = null
    private var openAt: Duration? = null
    private var leftAt: Duration? = null
    private var leftAsking = false

    internal val stands: StateFlow<LockStands> = now.asStateFlow()

    /**
     * Whether the user has the app before them, and it is open. Only then does it load a page, call a
     * host or have the camera open.
     *
     * It is one flow, set within the call that changes either. Two that somebody puts together would say
     * for a moment, as the user is back after a long time, that the app is in front and open still.
     *
     * **Whoever wants to open something for the user waits for it,** with `inUse.first { it }`, and has
     * in memory until then what that is. There is nothing else to ask the lock. What the app does
     * without a screen shows nothing to anybody, and never asks it.
     */
    val inUse: StateFlow<Boolean> = used.asStateFlow()

    /**
     * Whether the user has a screen of the app before them, open or locked. It is so before [inUse] is,
     * and until after that.
     *
     * **It lets nobody do anything for whoever is there,** who may still have to prove who they are. By it
     * goes only what is made ready in memory, to be there as the app opens.
     */
    val isInFront: StateFlow<Boolean> = front.asStateFlow()

    private val leftJustNow get() = leftAt?.let { clock() - it }.stillCounts()

    /** A screen of the app starts. To be called before anything goes by [stands]. */
    fun comes() {
        screens++
        if (screens > 1) return
        if (leftAsking && leftJustNow) {
            visit.goesOn()
        } else {
            dialog.ends()
            visit = Visit()
            switch.asked(couldAsk = true)
        }
        front.value = true
        decides()
        looks()
    }

    /** A screen of the app is before the user, and Android's dialog can open [over] it. */
    internal fun resumes(over: Asks) {
        asks = over
        decides()
    }

    /** A screen of the app stops. */
    fun leaves() {
        screens--
        if (screens > 0) return
        used.value = false
        front.value = false
        look?.cancel()
        asks = null
        leftAt = clock()
        leftAsking = dialog.isFor != null
        if (visit.isOpen) openAt = leftAt
    }

    /** The button on the lock's screen. */
    fun unlock() {
        if (!visit.isOpen) begins(AsksFor.Unlocking)
    }

    /** Turns the lock off once the user has proven who they are, also if they just did. */
    fun turnOff() {
        if (visit.isOpen) begins(AsksFor.TurningOff)
    }

    fun turnOn() = switch.turns(isOn = true)

    private fun begins(what: AsksFor) {
        val over = asks ?: return
        visit.wasAsked = true
        visit.says = null
        switch.asked(couldAsk = true)
        dialog.opens(over, what) { hears(what, it) }
        decides()
    }

    private fun hears(
        what: AsksFor,
        answer: Answer,
    ) {
        if (!isInFront.value && !leftJustNow) return
        if (answer == Answer.Proven) {
            openAt = clock()
            if (what == AsksFor.TurningOff) switch.turns(isOn = false)
        }
        visit.says = (answer as? Answer.Failed)?.says
        if (what == AsksFor.TurningOff) switch.asked(couldAsk = answer !is Answer.Failed)
        // Else it is decided as the app comes.
        if (isInFront.value) {
            if (answer is Answer.Failed) looks()
            decides()
        }
    }

    /** Changes nothing any more once the app is open. */
    private fun decides() {
        if (visit.isOpen) return
        val sinceOpen = openAt?.let { clock() - it }
        val known = Known(switch.isOn, visit.hasScreenLock, sinceOpen, visit.key)
        when (decide(known)) {
            Decision.Open -> {
                visit.isOpen = true
                now.value = LockStands.Open
                if (dialog.isFor == AsksFor.Unlocking) dialog.ends()
                used.value = true
            }

            Decision.Looks -> {
                now.value = LockStands.Looking
            }

            Decision.Asks -> {
                now.value = LockStands.Asking(visit.says)
                if (!visit.wasAsked) begins(AsksFor.Unlocking)
            }
        }
    }

    private fun looks() {
        look?.cancel()
        look =
            scope.launch {
                withTimeoutOrNull(LONGEST_LOOK) { learns() }
                visit.key = visit.key ?: KeySays.CannotTell
                decides()
            }
    }

    /** One after the other, as the key needs a screen lock, and is nobody's business without a lock. */
    private suspend fun learns() {
        if (switch.isOn == null) switch.reads()
        decides()
        visit.hasScreenLock = beside.answers(screenLock).also(switch::hears)
        decides()
        if (!visit.isOpen && visit.key == null) visit.key = beside.answers(key)
    }

    internal companion object {
        /** Longer than any of it takes on a phone that is well. */
        val LONGEST_LOOK = 2.seconds

        /** The lock of this [app], which has one alone. Its [scope] is on Android's main thread. */
        fun of(
            app: Context,
            beside: CoroutineDispatcher,
            scope: CoroutineScope,
        ): AppLock {
            val file = SwitchFile(File(app.noBackupFilesDir, "lock"))
            return AppLock(
                switch = LockSwitch(file, beside, scope),
                key = UnlockKey()::looks,
                screenLock = { app.hasScreenLock() },
                clock = { SystemClock.elapsedRealtime().milliseconds },
                beside = beside,
                scope = scope,
            )
        }
    }
}

/**
 * What [question] gives, asked on this dispatcher. Whoever waits can give up while it still goes on: a
 * call that waits for the Keystore or the disk ends by itself alone.
 */
internal suspend fun <T> CoroutineDispatcher.answers(question: () -> T): T =
    CoroutineScope(this).async { question() }.await()

private fun Context.hasScreenLock(): Boolean? =
    try {
        getSystemService(KeyguardManager::class.java).isDeviceSecure
    } catch (expected: RuntimeException) {
        // Whatever the system's part of it throws. The app asks then.
        null
    }
