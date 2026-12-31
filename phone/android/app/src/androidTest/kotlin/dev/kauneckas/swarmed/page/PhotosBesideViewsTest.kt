package dev.kauneckas.swarmed.page

import android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK
import android.app.Instrumentation.ActivityMonitor
import android.app.Instrumentation.ActivityResult
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.provider.MediaStore
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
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

    /** What each field takes that the app was asked about, in order: the page's own and the view's. */
    private val fields = Collections.synchronizedList(mutableListOf<List<String>>())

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
        showsPage()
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

            pressesPlus(kind, "the page hears of its field") { web.says("seen.length") == "1" }
            Thread.sleep(A_MOMENT)
            assertEquals("the page alone opens one", listOf<String?>(screen), opened)
            val (asked, answered) = web.saysIn("asks", "[asked, answered]").split(",")
            tell("$kind: the view asked $asked times, and was answered $answered times")
            assertTrue("it hears each time that nothing was chosen", answered.toInt() > MANY)
        }
        for (one in words()) {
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
        showsPage()
        offers("announcedPhoto", "one")
        opens = true
        touchAtOnce(down = VIEW)
        web.until("viewSaid.asks !== undefined")
        pressesPlus("one", "the picker is open") { rule.scenario.state != Lifecycle.State.RESUMED }
        Thread.sleep(A_MOMENT)
        web.says("views.asks.remove()")
        instrumentation.uiAutomation.performGlobalAction(GLOBAL_ACTION_BACK)
        until("the app is in front") { rule.scenario.state == Lifecycle.State.RESUMED }

        opens = false
        opened.clear()
        offers("announcedPhoto", "one")
        // No view asks for anything now, so nothing may be lost any more.
        pressesPlus("one", "the page hears of its field", atMost = 1) {
            web.says("seen.length") == "1"
        }
        assertEquals(1, opened.size)
    }

    /** Shows the page, and hears of each field that the app is asked about. */
    private fun showsPage() {
        showPage()
        onMain {
            val own = checkNotNull(web.webChromeClient)
            web.webChromeClient =
                object : WebChromeClient() {
                    override fun onShowFileChooser(
                        view: WebView,
                        chosen: ValueCallback<Array<Uri>>,
                        params: FileChooserParams,
                    ): Boolean {
                        fields += params.acceptTypes.toList()
                        return own.onShowFileChooser(view, chosen, params)
                    }
                }
        }
    }

    /**
     * Presses the plus until [holds], [atMost] this often, and prints how often that was.
     *
     * While a view keeps asking, WebView can drop the page's own field: see [PhotoChooser]. A user would
     * press again then, and so does this, but for nothing else: whatever else goes wrong is an error,
     * which says how far the presses came.
     */
    private fun pressesPlus(
        kind: String,
        what: String,
        atMost: Int = MOST_PRESSES,
        holds: () -> Boolean,
    ) {
        var presses = 0
        var lost = 0
        try {
            while (lost == presses && presses < atMost) {
                presses += 1
                if (!pressLeads(what, holds)) lost += 1
            }
            check(lost < presses) { "it did not come to this: $what" }
        } catch (late: IllegalStateException) {
            throw AssertionError("${late.message}. ${howFar()}", late)
        } finally {
            val late = if (presses == MOST_PRESSES) ", the last after the view's flood" else ""
            tell("$kind: presses of the plus: $presses, lost: $lost$late")
        }
    }

    /** Presses once and waits until [holds]. False if WebView has dropped the page's field instead. */
    private fun pressLeads(
        what: String,
        holds: () -> Boolean,
    ): Boolean {
        val before = words().size
        touchAtOnce(down = PLUS)
        // The page opens its field right as it has the word, so only from then on can that be lost.
        until(what) { holds() || words().size > before }
        val lostFrom = SystemClock.elapsedRealtime() + LONG_ENOUGH
        until(what) { holds() || (SystemClock.elapsedRealtime() >= lostFrom && isDropped()) }
        return holds()
    }

    /** Whether the app was not asked about the field with the last word, and the page heard nothing. */
    private fun isDropped(): Boolean {
        val word = words().last().getString("word")
        return fields.toList().flatten().none { word in it } && web.says("seen.length") == "0"
    }

    /** Each word that the page was given for a field, and how long that took. */
    private fun words(): List<JSONObject> {
        val given = JSONArray(web.says("JSON.stringify(words)"))
        return List(given.length()) { given.getJSONObject(it) }
    }

    /** How far the presses of the plus came: to the page, to the app and to Android. */
    private fun howFar(): String {
        val words = words()
        val asked = fields.toList()
        val takes = asked.flatten().toString()
        val own = words.count { it.getString("word") in takes }
        val took = words.map { it["took"] }
        return "The page was given a word after $took ms, the app was asked about $own fields " +
            "with one and ${asked.size} in all, Android about the screens " +
            "$opened, and the page heard of its fields: ${web.says("seen")}"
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

        /** Longer than a field waits in WebView's line behind the four before it, in milliseconds. */
        const val LONG_ENOUGH = 2_000L

        /**
         * Three that are lost take longer than a view asks after its touch ([ASKS]). So the fourth comes
         * when no view asks any more, and one that leads nowhere then is no matter of chance.
         */
        const val MOST_PRESSES = 4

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
