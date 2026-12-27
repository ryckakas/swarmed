package dev.kauneckas.swarmed.page

import android.content.Intent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** That a link leads out of the app only after a touch, and only to a website or a new mail. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class LinksTest {
    /** The link that a press on [address] opens in another app, or null if there is none. */
    private fun out(address: String): OutwardLink? = (leads(address, true) as? Leads.Out)?.link

    @Test
    fun `the root page's own address is a reload, with or without a touch`() {
        for (address in listOf("$PAGE_ADDRESS/", "$PAGE_ADDRESS/#", "$PAGE_ADDRESS/#a?b#c")) {
            assertEquals(address, Leads.Reloads, leads(address, touched = false))
            assertEquals(address, Leads.Reloads, leads(address, touched = true))
        }
    }

    @Test
    fun `any other address of the page's or the views' leads nowhere`() {
        val addresses =
            listOf(PAGE_ADDRESS, VIEWS_ADDRESS).flatMap { own ->
                val host = own.substringAfter("://")
                listOf(
                    own,
                    "$own/index.html",
                    "$own/assets/a.js",
                    "$own/?a",
                    "$own/?#a",
                    "$own#a",
                    "$own/a#$own/",
                    "$own//",
                    "$own:443/",
                    "$own:8443/",
                    "$own./",
                    "$own../",
                    "http://$host/",
                    "https://${host.uppercase()}/",
                    "https://user@$host/",
                    "https://user:word@$host/",
                    "https://example.com@$host/",
                    "https://%${host.first().code.toString(radix = 16)}${host.drop(1)}/",
                    "blob:$own/0b5c2b1e",
                )
            } + "$VIEWS_ADDRESS/"
        for (address in addresses) {
            assertEquals(address, Leads.Nowhere, leads(address, touched = true))
            assertEquals(address, Leads.Nowhere, leads(address, touched = false))
        }
    }

    @Test
    fun `a website is opened as it is written, by whatever opens the links of a page`() {
        val addresses =
            listOf(
                "https://example.com/",
                "http://example.com/a%20b?c=d&e=%F0%9F%8C%B9#f",
                "https://example.com:8443/a|b",
                "https://user@example.com/",
                "http://localhost:3000/",
                "http://192.168.1.2/",
                "http://[::1]:8080/a",
                "https://xn--bcher-kva.example/",
                "https://example.com/?to=$PAGE_ADDRESS/",
                "https://app.swarmed.invalid.example.com/",
            )
        for (address in addresses) {
            val intent = checkNotNull(out(address)) { address }.intent()
            assertEquals(address, intent.dataString)
            assertEquals(Intent.ACTION_VIEW, intent.action)
            assertEquals(setOf(Intent.CATEGORY_BROWSABLE), intent.categories)
            assertNamesNobody(intent)
        }
    }

    @Test
    fun `a mail goes to mail apps alone`() {
        val intent = checkNotNull(out("$MAIL_TO_A?subject=b&bcc=c@example.com")).intent()
        assertEquals("$MAIL_TO_A?subject=b", intent.dataString)
        assertEquals(Intent.ACTION_SENDTO, intent.action)
        assertNull(intent.categories)
        assertNamesNobody(intent)
    }

    private fun assertNamesNobody(intent: Intent) {
        assertNull(intent.component)
        assertNull(intent.`package`)
        assertNull(intent.extras)
        assertNull(intent.type)
        assertNull(intent.selector)
        assertNull(intent.clipData)
        assertEquals(0, intent.flags)
    }

    @Test
    fun `without a touch nothing leads out of the app`() {
        for (address in listOf("https://example.com/", "http://example.com/", MAIL_TO_A)) {
            assertEquals(address, Leads.Nowhere, leads(address, touched = false))
        }
    }

    @Test
    fun `every other kind of address leads nowhere`() {
        val addresses =
            listOf(
                "",
                "/",
                "example.com",
                "//example.com/",
                "https:",
                "https://",
                "https:///",
                "https:///a",
                "https://:80/",
                "https:example.com",
                "https:/example.com/",
                " https://example.com/",
                "HTTPS://example.com/",
                "tel:112",
                "sms:112?body=a",
                "smsto:112",
                "geo:0,0",
                "market://details?id=com.example",
                "intent://example.com/#Intent;scheme=https;package=com.example;end",
                "intent:#Intent;component=com.example/.Main;end",
                "android-app://com.example/https/example.com/",
                "content://settings/system",
                "file:///etc/hosts",
                "data:text/html,a",
                "javascript:1",
                "blob:https://example.com/0b5c2b1e",
                "view-source:https://example.com/",
                "chrome://crash",
                "about:blank",
                "ws://example.com/",
                "ftp://example.com/",
                "mailto",
                "MAILTO:a@example.com",
                "mailto:",
                "mailto:?bcc=a@example.com",
            )
        for (address in addresses) {
            assertEquals(address, Leads.Nowhere, leads(address, touched = true))
        }
    }

    @Test
    fun `an address that is too long for another app leads nowhere`() {
        val site = "https://example.com/"
        val longest = site + "a".repeat(LONGEST_LINK - site.length)
        assertEquals(longest, out(longest)?.address)
        assertNull(out(longest + "a"))
        val mail = "$MAIL_TO_A?body="
        val fits = mail + "a".repeat(LONGEST_LINK - mail.length)
        assertEquals(fits, out(fits)?.address)
        // Each of these letters is one here, and six once it is encoded.
        assertNull(out(mail + "\u00e4".repeat(LONGEST_LINK - mail.length)))
    }

    @Test
    fun `what a link says is in no text of it`() {
        for (address in listOf("https://example.com/rose", "mailto:rose@example.com")) {
            val leads = leads(address, touched = true)
            assertFalse(address, "$leads ${out(address)}".contains("rose"))
        }
    }

    private companion object {
        const val MAIL_TO_A = "mailto:a@example.com"
    }
}
