package dev.kauneckas.swarmed.page

import android.os.Bundle
import android.webkit.WebView
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** Has phone/device-test.sh print [words] among the results, which show nothing else of a test. */
fun tell(words: String) {
    val status = Bundle().apply { putString("said", words) }
    InstrumentationRegistry.getInstrumentation().sendStatus(SAID, status)
}

/** Runs [does] on Android's main thread, where alone a WebView may be touched, and gives what it gave. */
fun <T> onMain(does: () -> T): T {
    var given: Result<T>? = null
    InstrumentationRegistry.getInstrumentation().runOnMainSync { given = runCatching(does) }
    return checkNotNull(given).getOrThrow()
}

/** What [script] comes to in the page, as text. Null and undefined are `null`. */
fun WebView.says(script: String): String = says(script, LONGEST)

private fun WebView.says(
    script: String,
    longest: Long,
): String {
    val said = CompletableFuture<String>()
    onMain { evaluateJavascript("String($script)", said::complete) }
    // It comes as JSON, which may be a bare text only inside of something.
    return JSONArray("[${said.get(longest, TimeUnit.SECONDS)}]").getString(0)
}

/**
 * Waits until [script] is true in the page. One that is not there yet says something else, and one
 * that makes way for the next while it is asked never answers.
 */
fun WebView.until(script: String) =
    until(script) {
        try {
            says(script, SOON) == "true"
        } catch (_: TimeoutException) {
            false
        }
    }

/**
 * Whether [window] shows the page or frame that has [function], and all of it, to be waited for with
 * [until].
 *
 * The function alone does not say so. The scripts are in the head, so it is there before the place
 * that a test puts things into. Whatever does that in between throws: a frame then never comes, and
 * a way out that nobody tried counts as one that is shut. Nor does the document alone say so, as an
 * empty one is complete too, such as that of a frame before its file comes.
 */
fun isWhole(
    function: String,
    window: String = "self",
) = "typeof $window.$function === 'function' && $window.document.readyState === 'complete'"

/** Waits until [holds], and fails with [what] if that takes too long even for a slow emulator. */
fun until(
    what: String,
    holds: () -> Boolean,
) {
    val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(LONGEST)
    while (!holds()) {
        check(System.nanoTime() < end) { "it did not come to this: $what" }
        Thread.sleep(OFTEN)
    }
}

/** No result of a test's has this number. */
private const val SAID = 2
private const val LONGEST = 30L
private const val SOON = 2L
private const val OFTEN = 50L
