package dev.kauneckas.swarmed.page

import android.webkit.CookieManager
import android.webkit.WebView
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.hosts.HostId
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotSame
import org.junit.Test
import org.junit.runner.RunWith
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
