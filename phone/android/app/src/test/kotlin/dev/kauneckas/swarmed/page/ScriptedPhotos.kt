package dev.kauneckas.swarmed.page

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.webkit.ValueCallback
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.contract.ActivityResultContract
import androidx.core.app.ActivityOptionsCompat

/** Android's screens as a test has them: each opens, and says what came of it when the test does. */
class ScriptedScreens : ActivityResultRegistry() {
    /** What was opened, in order. */
    val opened = mutableListOf<Intent>()

    /** Why none opens, if none does. */
    var refuses: RuntimeException? = null
    private var number = 0

    override fun <I, O> onLaunch(
        requestCode: Int,
        contract: ActivityResultContract<I, O>,
        input: I,
        options: ActivityOptionsCompat?,
    ) {
        refuses?.let { throw it }
        number = requestCode
        opened += input as Intent
    }

    /** The user is done in the screen that was opened last. */
    fun ends(
        code: Int = Activity.RESULT_OK,
        with: Intent? = null,
    ) {
        check(dispatchResult(number, code, with)) { "nobody ever asked for it" }
    }

    /** The same for the app's next start, which knows no more of this than what Android has kept. */
    fun restarted(): ScriptedScreens {
        val kept = Bundle().also(::onSaveInstanceState)
        return ScriptedScreens().also {
            it.onRestoreInstanceState(kept)
            it.number = number
        }
    }
}

/** Whoever asked for photos, and what they were given. As WebView's, it takes one answer alone. */
class Waits : ValueCallback<Array<Uri>> {
    private val given = mutableListOf<List<Uri>?>()

    /** Whether there was an answer, whatever it was. */
    val isOver: Boolean get() = given.isNotEmpty()

    /** The answer, which there has to be by now. */
    val got: List<Uri>? get() = given.single()

    override fun onReceiveValue(photos: Array<Uri>?) {
        check(given.isEmpty()) { "a second answer, on which WebView throws" }
        given += photos?.toList()
    }
}
