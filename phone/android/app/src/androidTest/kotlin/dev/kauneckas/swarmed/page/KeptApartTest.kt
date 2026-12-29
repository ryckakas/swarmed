package dev.kauneckas.swarmed.page

import android.webkit.CookieManager
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.hosts.HostId
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID

/** That what a page keeps on the phone is there for its own host's next page, and for no other's. */
@RunWith(AndroidJUnit4::class)
class KeptApartTest : ShowsThePage() {
    private val one = HostId(ByteArray(32) { (it + 1).toByte() })
    private val other = HostId(ByteArray(32) { (it + 101).toByte() })

    @Test
    fun a_page_finds_what_its_own_host_s_last_one_kept_and_nothing_of_another_host_s() {
        val marks = mapOf(one to mark(), other to mark())
        showPage(one)
        val first = web
        web.keep(marks.getValue(one))

        showPage(other)
        val between = web.found()
        assertFalse("$between", marks.getValue(one) in between.values)
        web.keep(marks.getValue(other))

        // Another WebView of the same profile finds it, so what is kept does get from one to the next.
        showPage(one)
        assertNotSame(first, web)
        assertEquals(PLACES.associateWith { marks.getValue(one) } + REFUSED, web.found())
        showPage(other)
        assertEquals(PLACES.associateWith { marks.getValue(other) } + REFUSED, web.found())
    }

    @Test
    fun neither_page_finds_what_the_other_s_keeps_while_both_are_there() {
        val marks = mapOf(one to mark(), other to mark())
        showPage(one)
        val first = shown
        first.web.keep(marks.getValue(one))
        showBeside(other)
        val second = shown
        val itsProfile = profile()
        val nothing = second.web.found()
        assertFalse("$nothing", marks.getValue(one) in nothing.values)
        second.web.keep(marks.getValue(other))

        // The one that waits is asked too, and again once it is shown.
        val ones = PLACES.associateWith { marks.getValue(one) } + REFUSED
        val others = PLACES.associateWith { marks.getValue(other) } + REFUSED
        assertEquals(ones, first.web.found())
        assertEquals(others, second.web.found())
        showAgain(first)
        assertEquals(ones, first.web.found())
        assertEquals(others, second.web.found())
        assertNotEquals(itsProfile, profile())
    }

    @Test
    fun a_page_keeps_no_cookie_and_no_service_worker_where_a_bare_webview_keeps_both() {
        val mark = mark()
        val bare = showBare()
        onMain { CookieManager.getInstance().setAcceptCookie(true) }
        bare.loadPage()
        bare.keep(mark)
        assertEquals((PLACES + REFUSED.keys).associateWith { mark }, bare.found())
        bare.says("forgetServiceWorkers()")
        bare.until("serviceWorkers === 0")
        onMain { bare.destroy() }

        showPage(one)
        web.keep(mark)
        assertEquals(PLACES.associateWith { mark } + REFUSED, web.found())
    }

    @Test
    fun a_look_is_in_the_first_word_to_the_same_host_s_next_page_and_to_no_other_host_s() {
        showPage(one)
        assertEquals("null", web.says(LOOK))
        web.says("say({ type: 'look', text: 'dark, with roses', background: '#1a1420' })")
        // What the page asks for after it comes after it.
        web.says("show('after_the_look')")
        web.until("answer !== null")

        showPage(other)
        assertEquals("null", web.says(LOOK))
        showPage(one)
        assertEquals("dark, with roses #1a1420", web.says(LOOK))
    }

    @Test
    fun the_name_of_a_profile_is_another_for_each_host_and_does_not_say_which() {
        showPage(one)
        val name = profile()
        assertFalse(name, one.bytes().toHexString().take(8) in name.lowercase())
        assertFalse(name, "Studio" in name)
        showPage(other)
        assertNotEquals(name, profile())
    }

    /**
     * WebView deletes no profile in the run of the app that used it. So each run of this leaves one
     * behind, and deletes that of the run before: only a second one holds all of it. That is why
     * phone/device-test.sh runs this class once more, and says so to it. It fails then if there is
     * nothing to delete. Any other run says that this was not checked.
     */
    @Test
    fun what_a_forgotten_host_s_page_kept_goes_at_once_and_its_profile_at_the_next_start() {
        val note = File(app.noBackupFilesDir, "profile-of-a-test")
        val before = note.takeIf { it.exists() }?.readLines()
        // First, so that a run that fails here does not have every later one fail too.
        note.delete()
        when {
            before != null -> assertGoes(profile = before.first(), mark = before.last())
            isSecondRun() -> fail("the run before this one left no profile to delete")
            else -> tell("NOT CHECKED here: that the profile goes at the next start")
        }

        val profile = UUID.randomUUID().toString()
        val mark = mark()
        showPage(one, profile = profile)
        assertEquals(profile, profile())
        web.keep(mark)
        closePage()
        onMain { AndroidWeb(app).empty(profile) }
        until("a page finds nothing") {
            showPage(one, profile = profile)
            val found = web.found()
            closePage()
            found.values.all { it == null }
        }
        assertEquals(
            "not in this run",
            emptySet<String>(),
            onMain { AndroidWeb(app).delete(setOf(profile)) },
        )
        assertTrue("not in this run", profile in profiles())
        note.writeText("$profile\n$mark")
    }

    /** As the app does it at its start, before any page. */
    private fun assertGoes(
        profile: String,
        mark: String,
    ) {
        tell("${filesWith(mark).size} files still have what the page of the run before kept")
        assertTrue("there still", profile in profiles())
        assertEquals(setOf(profile), onMain { AndroidWeb(app).delete(setOf(profile)) })
        assertFalse("gone", profile in profiles())
        until("no file has it") { filesWith(mark).isEmpty() }
        tell("Checked: the profile of the run before is gone, and no file has what it held")
    }

    /** Whether phone/device-test.sh has run this class right before, in another process. */
    private fun isSecondRun() =
        InstrumentationRegistry.getArguments().getString("second_run") == "true"

    private fun profiles(): List<String> =
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            onMain { ProfileStore.getInstance().allProfileNames }
        } else {
            error("this WebView has no profiles")
        }

    /** The files of the app that have [mark] in them, in either way that WebView writes a text. */
    private fun filesWith(mark: String): List<File> {
        val texts =
            listOf(Charsets.ISO_8859_1, Charsets.UTF_16LE).map { charset ->
                String(mark.toByteArray(charset), Charsets.ISO_8859_1)
            }
        val webViews =
            app.dataDir
                .listFiles()
                .orEmpty()
                .filter { "webview" in it.name.lowercase() }
        return webViews.flatMap { it.walk() }.filter(File::isFile).filter { file ->
            // One may go while this looks.
            val has = runCatching { String(file.readBytes(), Charsets.ISO_8859_1) }.getOrDefault("")
            texts.any { it in has }
        }
    }

    private fun mark() = "mark${UUID.randomUUID()}".replace("-", "")

    private fun WebView.loadPage() {
        onMain { loadUrl("$PAGE_ADDRESS/") }
        until("typeof keep === 'function'")
    }

    private fun WebView.keep(mark: String) {
        says("keep('$mark')")
        until("took !== null")
    }

    /** For each place what the page finds there, and null for nothing. */
    private fun WebView.found(): Map<String, String?> {
        says("find()")
        until("found !== null")
        val found = JSONObject(says("JSON.stringify(found)"))
        return found.keys().asSequence().associateWith { name ->
            found.getString(name).takeUnless { found.isNull(name) }
        }
    }

    private companion object {
        val PLACES = listOf("localStorage", "indexedDB", "caches", "files")
        val REFUSED = mapOf("cookie" to null, "serviceWorker" to null)

        /** The look in the app's first word, or null. */
        const val LOOK = "told[0].look ? told[0].look.text + ' ' + told[0].look.background : null"
    }
}
