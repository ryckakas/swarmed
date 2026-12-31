package dev.kauneckas.swarmed.lock

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Runnable
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.plus
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import java.io.File
import kotlin.coroutines.CoroutineContext
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds

/** Android's dialog as a test has it: each opens, and is answered when the test does. */
internal class ScriptedAsks : Asks {
    class Dialog(
        val what: AsksFor,
        /** What the user or Android does. The app may not listen any more. */
        val answers: (Answer) -> Unit,
    ) {
        var wasEnded = false
    }

    /** All that were opened, in order. */
    val dialogs = mutableListOf<Dialog>()

    /** What Android answers before the dialog is even there, if it does. */
    var atOnce: Answer? = null

    override fun asks(
        what: AsksFor,
        answers: (Answer) -> Unit,
    ): () -> Unit {
        val dialog = Dialog(what, answers)
        dialogs += dialog
        atOnce?.let(answers)
        return { dialog.wasEnded = true }
    }
}

/** Where the disk and Android are asked. It does all at once, unless a test holds it up. */
internal class Beside : CoroutineDispatcher() {
    private val waiting = mutableListOf<Runnable>()
    var isHeldUp = false
        set(value) {
            field = value
            if (!value) goesOn()
        }

    /** What does all of it from now on, on threads of its own as on a phone. */
    @Volatile
    var threads: CoroutineDispatcher? = null

    override fun dispatch(
        context: CoroutineContext,
        block: Runnable,
    ) {
        if (isHeldUp) {
            waiting += block
        } else {
            threads?.dispatch(context, block) ?: block.run()
        }
    }

    /** What was begun until now comes to its end, and what comes after that waits as before. */
    fun goesOn() {
        val all = waiting.toList()
        waiting.clear()
        all.forEach(Runnable::run)
    }

    /** What was begun last comes to its end before all that was begun earlier. */
    fun lastGoesOn() = waiting.removeAt(waiting.lastIndex).run()
}

/** The app's lock on a phone that does what a test says. Its clock is that of the [test]. */
@OptIn(ExperimentalCoroutinesApi::class)
internal class ScriptedLock(
    private val test: TestScope,
    /** What outlives a start of the app. */
    val file: File,
) {
    var key = KeySays.NotProven
    var hasScreenLock: Boolean? = true

    /** How often each of the two was asked. */
    var looksAtKey = 0
    var looksForScreenLock = 0
    val beside = Beside()
    val asks = ScriptedAsks()

    /** As Android's main thread, which goes on at once where it is on it already. */
    private val scope = test.backgroundScope + UnconfinedTestDispatcher(test.testScheduler)
    val lock =
        AppLock(
            switch = LockSwitch(SwitchFile(file), beside, scope),
            key = { key.also { looksAtKey++ } },
            screenLock = { hasScreenLock.also { looksForScreenLock++ } },
            clock = { test.testScheduler.currentTime.milliseconds },
            beside = beside,
            scope = scope,
        )

    /** Each time that it was in use, or was not any more, with how it stood at that moment. */
    val uses = mutableListOf<Pair<Boolean, LockStands>>()

    init {
        scope.launch { lock.inUse.collect { uses += it to stands } }
    }

    /** Has [says] run now, and within each call that changes [what]. */
    fun hears(
        what: StateFlow<Boolean>,
        says: () -> Unit,
    ) {
        scope.launch { what.collect { says() } }
    }

    val stands get() = lock.stands.value
    val dialogs get() = asks.dialogs

    /** The user comes to the app, up to where they could press something. */
    fun comes() {
        lock.comes()
        lock.resumes(asks)
    }

    fun leaves() = lock.leaves()

    fun isAway(time: Duration) {
        leaves()
        passes(time)
    }

    fun passes(time: Duration) {
        test.advanceTimeBy(time)
        test.runCurrent()
    }

    /** What the dialog that was opened last is answered with. */
    fun answers(answer: Answer) = dialogs.last().answers(answer)

    /** The user comes and proves who they are. */
    fun opens() {
        comes()
        answers(Answer.Proven)
        check(stands == LockStands.Open) { "it stands as $stands" }
    }
}
