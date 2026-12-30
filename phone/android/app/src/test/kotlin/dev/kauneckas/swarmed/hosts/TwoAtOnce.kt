package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.hosts.StandInKeystore.At
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Two threads that ask the [keystore] at the same time. The first of them that comes to a place where it
 * can be held ([At]) waits there until it [goesOn] by what the other one does. So what a test is about
 * happens in each run of it, however fast either of them is.
 *
 * Every wait has an end, and the test fails if one comes to it.
 */
internal class TwoAtOnce(
    private val keystore: StandInKeystore,
    private val goesOn: Other.(At) -> Boolean,
) {
    private lateinit var threads: List<Thread>
    private val firsts = ConcurrentHashMap<At, Thread>()
    private val times = ConcurrentHashMap<Pair<Thread, At>, Int>()

    /** The one that the first does not go on without. */
    inner class Other(
        private val thread: Thread,
    ) {
        /** How often it has come to this place until now. */
        fun was(at: At): Int = times[thread to at] ?: 0

        /**
         * Whether it waits for a key's lock: nothing else holds a thread up in the safe's own code. What it
         * runs is asked in between, so that it is of a moment in which the thread was held up.
         */
        val isAtLock: Boolean get() = isHeldUp() && isInSafe() && isHeldUp()

        private fun isHeldUp() = thread.state == Thread.State.BLOCKED

        private fun isInSafe(): Boolean {
            val safe = AndroidKeySafe::class.java.name
            val runs = thread.stackTrace.firstOrNull()?.className
            return runs == safe || runs?.startsWith("$safe$") == true
        }
    }

    /** What [one] and [other] give, each on a thread of its own. */
    fun <T> run(
        one: () -> T,
        other: () -> T,
    ): List<T> {
        val both = listOf(FutureTask(one), FutureTask(other))
        threads = both.map { thread(start = false, isDaemon = true, block = it::run) }
        keystore.comesTo = ::comes
        try {
            threads.forEach(Thread::start)
            return both.map { it.get(2 * LONGEST, TimeUnit.SECONDS) }
        } finally {
            keystore.comesTo = {}
        }
    }

    private fun comes(at: At) {
        val own = Thread.currentThread()
        times.merge(own to at, 1, Int::plus)
        if ((firsts.putIfAbsent(at, own) ?: own) !== own) return
        val other = Other(threads.single { it !== own })
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(LONGEST)
        while (!other.goesOn(at)) {
            // No other kind of exception, or the safe could take it for one of the Keystore's.
            if (System.nanoTime() > end) throw AssertionError("the other one did not come: $at")
            Thread.sleep(1)
        }
    }

    private companion object {
        /** In seconds, for a computer that has much else to do. */
        const val LONGEST = 20L
    }
}
