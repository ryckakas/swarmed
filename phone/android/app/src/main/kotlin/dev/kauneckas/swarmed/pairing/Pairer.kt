package dev.kauneckas.swarmed.pairing

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.HOST_NAME_LENGTH
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.shownName
import dev.kauneckas.swarmed.rust.Broke
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Pairs the phone with a host: from the code to the host's name and colour.
 *
 * - **The app has it and no screen does,** so a pairing goes on while the phone is turned or the user
 *   is in another app, as they may be to compare the number.
 * - **One pairing at a time.** What is begun ends what went on before, and calls no host until that
 *   has let go of its phone.
 * - **A code lives in here for as long as it may be tried again,** in memory alone. It is in no text
 *   field, no saved state and no log.
 *
 * All of it is for the thread that draws, on which [scope] has to be.
 */
class Pairer internal constructor(
    private val rust: Rust,
    private val hosts: Hosts,
    private val scanner: CodeScanner,
    /**
     * Says when the phone is to call at once. A pairing never rests, unlike a link: the user may be
     * in another app to compare the number, and its time runs on.
     */
    private val watch: Watch,
    /** What the phone calls itself until the user changes it, or if they leave nothing of it. */
    private val model: String,
    private val scope: CoroutineScope,
) {
    private val stands = MutableStateFlow<Step?>(null)
    private val opens = MutableStateFlow(false)
    private val none = MutableStateFlow(false)

    /** Where the pairing stands, or null if there is none. */
    val step: StateFlow<Step?> = stands.asStateFlow()

    /** Whether the camera is being opened, which takes a moment, or is open. */
    val opening: StateFlow<Boolean> = opens.asStateFlow()

    /**
     * Whether the last scan ended without a code. The user may have left the camera, or Google's
     * scanner may have failed: it says the same for both.
     */
    val nothingScanned: StateFlow<Boolean> = none.asStateFlow()

    /** What the phone calls itself when a host asks its user about it. */
    var phoneName by mutableStateOf(model)
        private set

    /** Where the user was before what goes on now, and comes back to when they stop it. */
    private var before: Step? = null
    private var work: Job? = null

    /** The host that is being asked, and the lock of whoever asks one. */
    private var asking: Asking? = null
    private val one = Mutex()

    init {
        scope.launch {
            watch.wanted
                .distinctUntilChangedBy { it.times }
                .drop(1)
                .collect { asking?.tryNow() }
        }
    }

    fun namePhone(name: String) {
        phoneName = name.take(HOST_NAME_LENGTH)
    }

    /** Shows where a code is scanned or pasted, though the phone has a host. */
    fun start() {
        none.value = false
        stands.value = Step.Start
    }

    fun scan() {
        // A second press would open a second camera above the first.
        if (opens.value) return
        begin(first = { opens.value = true }) {
            val scanned =
                scanner.scanOnceThere(watch.inFront) {
                    opens.value = false
                    stands.value = Step.WaitingForScanner
                }
            // The app may be locked behind the camera by now. It calls no host before it is open again,
            // and has the code in here alone until then.
            if (scanned is Scanned.Text) watch.inFront.first { it }
            opens.value = false
            when (scanned) {
                is Scanned.Text -> {
                    read(scanned.text)
                }

                is Scanned.GivenUp -> {
                    stands.value = before
                    none.value = true
                }

                is Scanned.NotThere -> {
                    over(Ending.NoScan.DidNotCome)
                }

                is Scanned.NoPlayServices -> {
                    over(Ending.NoScan.NoPlayServices)
                }

                is Scanned.NoCamera -> {
                    over(Ending.NoScan.NoCamera)
                }

                is Scanned.Failed -> {
                    over(Ending.NoScan.Failed(scanned.number))
                }
            }
        }
    }

    fun paste(pasted: Pasted) =
        begin {
            when (pasted) {
                is Pasted.Text -> read(pasted.text)
                is Pasted.Empty -> over(Ending.NothingPasted.Empty)
                is Pasted.NoText -> over(Ending.NothingPasted.NoText)
            }
        }

    /**
     * Goes on with the same code, after an ending that allows it.
     *
     * [withNewKey] is the user's yes to the question whether to make a new key, and does nothing unless
     * that is open. It counts for this one press: Stop leads back to the ending and not to the question,
     * and whatever ends this try asks anew.
     */
    fun tryAgain(withNewKey: Boolean = false) {
        val over = stands.value as? Step.Over ?: return
        val does = if (withNewKey) over.withNewKey.takeIf { over.isAsking } else over.again
        if (does == null) return
        over.isAsking = false
        begin(first = { stands.value = Step.Calling }, does = does)
    }

    /**
     * Gives the host the name and the colour that were chosen, and is done. If the phone cannot keep
     * them it says so and stays, unless the user [leaves] all the same.
     */
    fun nameHost(leaves: Boolean = false) {
        val naming = stands.value as? Step.Naming ?: return
        begin {
            val saved = hosts.describe(naming.host.id, naming.name, naming.colour)
            if (saved is Saved.Yes || leaves) stands.value = null else naming.notKept = true
        }
    }

    /** What Back and Stop do. Nothing goes on after it but the letting go. */
    fun back() {
        // While the host asks its user, the pairing ends by itself, and says what to answer there.
        if (asking?.end() == true) return
        // Back does not mean to drop what was typed. If that cannot be kept, it leaves once the user
        // has been told.
        (stands.value as? Step.Naming)?.let { return nameHost(leaves = it.notKept) }
        work?.cancel()
        opens.value = false
        none.value = false
        stands.value =
            when (val here = stands.value) {
                is Step.Calling, is Step.Number, is Step.WaitingForScanner -> before

                // From the question to the ending that led to it, and from an ending away.
                is Step.Over -> here.takeIf { it.isAsking }?.also { it.isAsking = false }

                is Step.Start, is Step.Naming, null -> null
            }
    }

    private fun begin(
        first: () -> Unit = {},
        does: suspend () -> Unit,
    ) {
        work?.cancel()
        opens.value = false
        none.value = false
        val here = stands.value
        if (here !is Step.WaitingForScanner) before = here
        // Before the rest, which may begin at once and get on far.
        first()
        work = scope.launch { does() }
    }

    private suspend fun read(text: String) {
        when (val read = rust.code(text)) {
            is CodeRead.Read -> pair(read.code)
            is CodeRead.Newer -> over(Ending.BadCode.Newer)
            is CodeRead.ForBrowser -> over(Ending.BadCode.ForBrowser)
            is CodeRead.NotOne -> over(Ending.BadCode.NotOne)
            is Broke -> over(Ending.NotPaired(read, afterNumber = false), again = { read(text) })
        }
    }

    private suspend fun pair(
        code: Code,
        mayLoseOthers: Boolean = false,
    ) {
        stands.value = Step.Calling
        // Without the yes to a new key, also after a try that had it: that was for one press.
        val again = suspend { pair(code) }
        one.withLock {
            // Not to be broken off: an attempt that got lost here would never be ended.
            when (val ready = withContext(NonCancellable) { hosts.ready(code, mayLoseOthers) }) {
                is Ready.KeyNotKept -> {
                    over(Ending.KeyNotKept, again)
                }

                is Ready.KeyNotFound -> {
                    over(Ending.KeyNotFound, again) { pair(code, mayLoseOthers = true) }
                }

                is Ready.Bug -> {
                    over(Ending.NotPaired(ready.broke, afterNumber = false), again)
                }

                is Ready.Go -> {
                    val name = shownName(phoneName).ifEmpty { model }
                    val asks = Asking(ready.attempt, code, name, again) { stands.value = it }
                    asking = asks
                    try {
                        asks.run()
                    } finally {
                        asking = null
                    }
                }
            }
        }
    }

    private suspend fun over(
        ending: Ending,
        again: (suspend () -> Unit)? = null,
        withNewKey: (suspend () -> Unit)? = null,
    ) {
        currentCoroutineContext().ensureActive()
        stands.value = Step.Over(ending, again, withNewKey)
    }
}
