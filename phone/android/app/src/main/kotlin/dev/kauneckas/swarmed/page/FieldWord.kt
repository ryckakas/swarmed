package dev.kauneckas.swarmed.page

import android.os.SystemClock
import java.security.SecureRandom

/**
 * The word by which the app knows the field for photos that the page itself opens.
 *
 * WebView says what a field for files takes, but not which frame has it, and somebody else's HTML in a
 * frame can open one as well. So the page says that it is about to, and is given a word, which it
 * writes among the kinds that its field takes. No frame can read either: neither what the app says to
 * the page nor what the page writes.
 *
 * - **It is good for one field,** for [GOOD_FOR] at most, and until there is another or it [goes].
 * - **A wrong one takes nothing from the page.** Else a frame that asks all the time would have the
 *   page's own field refused.
 * - **It is nobody else's to know:** it is in no log and in the text of no exception.
 *
 * All of it is for any thread.
 */
internal class FieldWord(
    /** The time in milliseconds, by a clock that nobody sets. */
    private val now: () -> Long = SystemClock::elapsedRealtime,
) {
    private var word: String? = null
    private var givenAt = 0L

    /** Another one, for the field that the page is about to open. */
    @Synchronized
    fun next(): String {
        val next = SecretWords.next()
        word = next
        givenAt = now()
        return next
    }

    /** Whether what a field [accepts] has the word that is good now, which then is so no more. */
    @Synchronized
    fun isIn(accepts: List<String>): Boolean {
        val its = word
        val isRight = its != null && accepts == listOf(PHOTOS, "$KIND$its")
        if (isRight) word = null
        return isRight && now() - givenAt < GOOD_FOR
    }

    /** From now on there is none that is good. */
    @Synchronized
    fun goes() {
        word = null
    }

    internal companion object {
        /** In milliseconds. The page waits a second for the word, and opens its field at once then. */
        const val GOOD_FOR = 3_000L

        /** What stands before the word: a kind of file that there is none of. */
        const val KIND = "application/x-swarmed-"
    }
}

/** Words that nobody can guess. */
internal object SecretWords {
    /** With so many of these [SIGNS] there are more than 2 to the 128th words. */
    private const val LENGTH = 25
    private const val SIGNS = "abcdefghijklmnopqrstuvwxyz0123456789"
    private val random = SecureRandom()

    /** Another one, of small letters and digits. */
    fun next(): String = String(CharArray(LENGTH) { SIGNS[random.nextInt(SIGNS.length)] })
}
