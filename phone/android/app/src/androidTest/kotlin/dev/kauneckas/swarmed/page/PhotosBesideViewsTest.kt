package dev.kauneckas.swarmed.page

import android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK
import android.app.Instrumentation.ActivityMonitor
import android.app.Instrumentation.ActivityResult
import android.content.Intent
import android.provider.MediaStore
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.util.Collections

/**
 * That the user chooses photos for the page alone, while a view beside it asks for some all the time.
 * The view has the upper half of the page, and the button for photos is below it.
 */
@RunWith(AndroidJUnit4::class)
class PhotosBesideViewsTest : ShowsThePage() {
    /** Which of Android's screens were asked for, in order. */
    private val opened = Collections.synchronizedList(mutableListOf<String?>())

    /** Whether the next one opens. Else the user goes back from it at once. */
    @Volatile
    private var opens = false
    private val monitor =
        object : ActivityMonitor() {
            override fun onStartActivity(intent: Intent): ActivityResult? {
                opened += intent.action
                return if (opens) null else ActivityResult(0, null)
            }
        }

    @Before
    fun shows() {
        instrumentation.addMonitor(monitor)
        host.views["asks"] = TestView.view("const most = Infinity; $ASKS")
    }

    @After
    fun hearsNoMore() = instrumentation.removeMonitor(monitor)

    /** Without what the app does about it the view gets the picker: it needs no word of the page's. */
    @Test
    fun a_view_that_was_touched_gets_a_picker_from_a_page_that_knows_no_view() {
        host.views["asks"] = TestView.view("const most = 1; $ASKS")
        showPage()
        // The app has given this page no document then, and takes the view for the page.
        web.takes { HasViews(it, host.views) }
        offers("photo", "one")
        touchAtOnce(down = VIEW)
        until("the view opens one") { opened.isNotEmpty() }
    }

    @Test
    fun the_plus_works_in_the_middle_of_all_that_a_view_asks_for() {
        showPage()
        val picker = PickVisualMedia().createIntent(app, PickVisualMediaRequest(ImageOnly)).action
        // The kinds that a page asks for, and the screen of this Android's that each has.
        val kinds = mapOf("one" to picker, "camera" to MediaStore.ACTION_IMAGE_CAPTURE)
        for ((kind, screen) in kinds) {
            opened.clear()
            offers("announcedPhoto", kind)
            touchAtOnce(down = VIEW)
            web.until("viewSaid.asks !== undefined")
            Thread.sleep(A_MOMENT)
            assertEquals("the view opens nothing", emptyList<String?>(), opened)

            touchAtOnce(down = PLUS)
            web.until("seen.length === 1")
            Thread.sleep(A_MOMENT)
            assertEquals("the page alone opens one", listOf<String?>(screen), opened)
            val (asked, answered) = web.saysIn("asks", "[asked, answered]").split(",")
            tell("$kind: the view asked $asked times, and was answered $answered times")
            assertTrue("it hears each time that nothing was chosen", answered.toInt() > MANY)
        }
        val words = JSONArray(web.says("JSON.stringify(words)"))
        for (at in 0 until words.length()) {
            val one = words.getJSONObject(at)
            tell("The word for the field came after ${one["took"]} ms")
            assertEquals(emptyList<String>(), logWith(one.getString("word")))
        }
    }

    @Test
    fun a_field_without_a_word_opens_nothing_once_there_was_a_view() {
        showPage()
        offers("photo", "one")
        touchAtOnce(down = PLUS)
        web.until("seen.length === 1")
        assertEquals("no photo", web.says("seen"))
        assertEquals(emptyList<String?>(), opened)
    }

    @Test
    fun the_plus_works_after_a_view_was_taken_away_that_asked_behind_the_open_picker() {
        showPage()
        offers("announcedPhoto", "one")
        opens = true
        touchAtOnce(down = VIEW)
        web.until("viewSaid.asks !== undefined")
        touchAtOnce(down = PLUS)
        until("the picker is open") { rule.scenario.state != Lifecycle.State.RESUMED }
        Thread.sleep(A_MOMENT)
        web.says("views.asks.remove()")
        instrumentation.uiAutomation.performGlobalAction(GLOBAL_ACTION_BACK)
        until("the app is in front") { rule.scenario.state == Lifecycle.State.RESUMED }

        opens = false
        opened.clear()
        offers("announcedPhoto", "one")
        touchAtOnce(down = PLUS)
        web.until("seen.length === 1")
        assertEquals(1, opened.size)
    }

    /** Shows the button for photos of this [kind], and the view above it, both to be touched. */
    private fun offers(
        name: String,
        kind: String,
    ) {
        web.says("offer('$name', '$kind')")
        web.until("isShown")
        web.says("delete viewSaid.asks")
        web.addView("asks")
        web.says("views.asks.style.cssText = '$ABOVE'")
        web.says("seen.length = 0")
        untilMeant()
    }

    private companion object {
        const val VIEW = 0.25f
        const val PLUS = 0.75f
        const val ABOVE =
            "position: fixed; left: 0; top: 0; width: 100%; height: 50%; border: 0; z-index: 1"
        const val MANY = 10

        /** Longer than a screen takes to be asked for. */
        const val A_MOMENT = 500L

        /**
         * From a touch on, `most` times and for as long as that touch counts and longer. Every
         * other time it guesses a word.
         */
        const val ASKS =
            """
            let asked = 0;
            let answered = 0;
            function asks() {
                const field = document.createElement("input");
                field.type = "file";
                const word = Math.random().toString(36).slice(2);
                field.accept = asked % 2 ? "image/*,application/x-swarmed-" + word : "image/*";
                field.oncancel = field.onchange = () => { answered += 1; };
                field.click();
                asked += 1;
            }
            addEventListener("click", () => {
                parent.postMessage("touched", "*");
                const began = performance.now();
                const again = setInterval(() => {
                    for (let time = 0; time < 3 && asked < most; time += 1) asks();
                    if (asked >= most || performance.now() - began > 6000) clearInterval(again);
                }, 0);
            });
            """
    }
}
