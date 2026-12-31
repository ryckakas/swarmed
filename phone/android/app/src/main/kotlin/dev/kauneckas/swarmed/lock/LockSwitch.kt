package dev.kauneckas.swarmed.lock

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** How the lock's switch stands in the list of hosts. */
internal data class SwitchStands(
    /** Off also where the phone has no screen lock: the app cannot be locked then. */
    val isOn: Boolean,
    val says: Says,
) {
    /** What the row says below its name. */
    enum class Says {
        On,
        Off,

        /** There is nothing to switch until the phone has one. */
        NoScreenLock,

        /** What was pressed last is not on the disk, so the switch is where it was. */
        NotKept,

        /** The user wanted the lock off, and Android could not ask who they are. So it is on. */
        CannotAsk,
    }
}

/**
 * The lock's switch as the app shows it, and what follows from it. It is for Android's main thread, and
 * has the disk read and written [beside] it.
 *
 * **It counts as on until the file was read,** and as long as nobody knows better.
 */
internal class LockSwitch(
    private val file: SwitchFile,
    private val beside: CoroutineDispatcher,
    private val scope: CoroutineScope,
) {
    private var kept: KeptSwitch? = null

    /**
     * What Android said last. It stays while Android is asked again, as nothing that is shown is to go
     * and come back with each return to the app.
     */
    private var hasScreenLock: Boolean? = null
    private var wasKept = true
    private var couldAsk = true

    /** One write after the other, in the order of the presses. */
    private val writing = Mutex()
    private val row = MutableStateFlow(rowNow())
    private val waits = MutableStateFlow(waitsNow())
    private val hides = MutableStateFlow(hidesNow())

    /** Whether the lock is on, or null as long as the file was not read. */
    val isOn: Boolean? get() = kept?.isOn

    val stands: StateFlow<SwitchStands> = row.asStateFlow()

    /** Whether the user is still to read that the phone has no screen lock. */
    val saysNoScreenLock: StateFlow<Boolean> = waits.asStateFlow()

    /** Whether the list of recent apps is to show no picture of the app. */
    val hidesPicture: StateFlow<Boolean> = hides.asStateFlow()

    /** Whoever waits for it can give up. What the file says counts all the same, once it is read. */
    suspend fun reads() =
        scope
            .launch {
                val read = beside.answers(file::read)
                // What was pressed meanwhile is newer.
                if (kept == null) kept = read
                tells()
            }.join()

    /** Android said whether the phone has a screen lock, or null if it did not say. */
    fun hears(hasScreenLock: Boolean?) {
        if (hasScreenLock != null) this.hasScreenLock = hasScreenLock
        // If it goes once more, that is another time.
        if (hasScreenLock == true && kept?.knowsNoScreenLock == true) knowsNoScreenLock(false)
        tells()
    }

    /**
     * Whether Android [couldAsk] when the user last wanted the lock off. That it could not is said until
     * they press again, or come to the app anew.
     */
    fun asked(couldAsk: Boolean) {
        this.couldAsk = couldAsk
        tells()
    }

    fun turns(isOn: Boolean) {
        couldAsk = true
        scope.launch {
            writing.withLock {
                wasKept = withContext(beside) { file.turns(isOn) }
                if (wasKept) kept = (kept ?: KeptSwitch()).copy(isOn = isOn)
            }
            tells()
        }
    }

    /** The user has read that there is no screen lock. It counts at once, whatever the disk does. */
    fun knowsNoScreenLock(knows: Boolean = true) {
        kept = kept?.copy(knowsNoScreenLock = knows)
        tells()
        scope.launch {
            writing.withLock { withContext(beside) { file.keepsNoScreenLock(knows) } }
        }
    }

    private fun tells() {
        row.value = rowNow()
        waits.value = waitsNow()
        hides.value = hidesNow()
    }

    private fun rowNow(): SwitchStands {
        val isOn = kept?.isOn != false
        val says =
            when {
                hasScreenLock == false -> SwitchStands.Says.NoScreenLock
                !wasKept -> SwitchStands.Says.NotKept
                !couldAsk -> SwitchStands.Says.CannotAsk
                isOn -> SwitchStands.Says.On
                else -> SwitchStands.Says.Off
            }
        return SwitchStands(isOn && hasScreenLock != false, says)
    }

    /** Whoever turned the lock off has read as much there. */
    private fun waitsNow(): Boolean =
        kept?.run { isOn && !knowsNoScreenLock && hasScreenLock == false } ?: false

    private fun hidesNow(): Boolean = kept?.isOn != false && hasScreenLock != false
}
