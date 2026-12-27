package dev.kauneckas.swarmed.page

import android.net.MailTo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** That a new mail holds whom it goes to, `cc`, its subject and its text, and nothing else. */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class MailLinkTest {
    private fun assertMade(made: Map<String, String?>) {
        for ((written, mail) in made) assertEquals(written, mail, mailOf(written))
    }

    @Test
    fun `what a mail may have stays`() =
        assertMade(
            mapOf(
                "mailto:a@example.com" to "mailto:a@example.com",
                "mailto:a@example.com,b@example.com" to "mailto:a@example.com,b@example.com",
                "mailto:a@example.com?cc=b@example.com&subject=c&body=d" to
                    "mailto:a@example.com?cc=b@example.com&subject=c&body=d",
                "mailto:?body=d&subject=c" to "mailto:?subject=c&body=d",
                "mailto:?to=a@example.com" to "mailto:a@example.com",
                "mailto:a%2Bb@example.com" to "mailto:a%2Bb@example.com",
                "mailto:a+b@example.com" to "mailto:a%2Bb@example.com",
                "mailto:a%40example.com" to "mailto:a@example.com",
                "mailto:?subject=a+b%20c%26d%3De" to "mailto:?subject=a%2Bb%20c%26d%3De",
                "mailto:?subject=%F0%9F%8C%B9" to "mailto:?subject=%F0%9F%8C%B9",
            ),
        )

    @Test
    fun `what a mail app may not show is left out, however its name is written`() {
        val hidden = "x@example.com"
        val fields =
            listOf(
                "bcc=$hidden",
                "BCC=$hidden",
                "Bcc=$hidden",
                "%62cc=$hidden",
                "%62%63%63=$hidden",
                "%42CC=$hidden",
                "bcc%20=$hidden",
                "%0D%0Abcc=$hidden",
                "resent-bcc=$hidden",
                "from=$hidden",
                "reply-to=$hidden",
                "in-reply-to=$hidden",
                "attach=/data/$hidden",
                "attachment=/data/$hidden",
                "Attachment=file:///data/$hidden",
                "content-type=$hidden",
                "x-anything=$hidden",
                "amp;cc=$hidden",
                "=$hidden",
                hidden,
                "",
            )
        for (field in fields) {
            val left = "mailto:a@example.com?subject=b"
            assertEquals(field, left, mailOf("mailto:a@example.com?$field&subject=b"))
            assertEquals(field, left, mailOf("mailto:a@example.com?subject=b&$field"))
            assertEquals(field, "mailto:a@example.com", mailOf("mailto:a@example.com?$field"))
        }
        assertEquals("mailto:a@example.com", mailOf("mailto:a@example.com#?bcc=$hidden"))
    }

    @Test
    fun `a field that is there twice is no way past the others`() =
        assertMade(
            mapOf(
                "mailto:?subject=a&subject=b&body=c&BODY=d" to "mailto:?subject=a&body=c",
                "mailto:?subject=&subject=b" to null,
                "mailto:a@example.com?to=b@example.com&TO=c@example.com" to
                    "mailto:a@example.com,b@example.com,c@example.com",
                "mailto:?cc=a@example.com&%63c=b@example.com" to
                    "mailto:?cc=a@example.com,b@example.com",
            ),
        )

    /** Android's own reader is asked, since it finds more fields in a link than there are. */
    @Test
    fun `a field cannot hold another one`() {
        val held =
            listOf(
                "a%26bcc%3Dx@example.com",
                "a%26BCC=x@example.com",
                "a%26%2562cc%3Dx@example.com",
                "a%2526bcc%253Dx@example.com",
                "a%26b%3Dc%26bcc%3Dx@example.com",
                "a%26attachment%3D/data/x",
                "a%26attach%3D/data/x",
                "a%0D%0ABcc:%20x@example.com",
                "a%0ABcc:%20x@example.com",
                "a%0DBcc:%20x@example.com",
            )
        val shown = setOf("to", "subject", "body", "b")
        for (link in held.flatMap { listOf("mailto:?subject=$it", "mailto:?body=$it") }) {
            val mail = mailOf(link)?.let(MailTo::parse) ?: continue
            assertEquals(link, emptySet<String>(), mail.headers.keys - shown)
            assertFalse(link, mail.subject.orEmpty().any(Char::isISOControl))
        }
        assertMade(
            mapOf(
                "mailto:?subject=a%0D%0Ab%00c%09d" to "mailto:?subject=a%20%20b%20c%20d",
                "mailto:?subject=%0D%0A" to null,
                "mailto:?subject=a%26bcc%3Dx@example.com" to null,
                "mailto:?body=a%26%2562cc%3Dx@example.com" to null,
                "mailto:?body=https://example.com/?a%3D1%26b%3D2" to
                    "mailto:?body=https%3A%2F%2Fexample.com%2F%3Fa%3D1%26b%3D2",
                "mailto:?body=bcc%3D1%20%26%20more" to "mailto:?body=bcc%3D1%20%26%20more",
            ),
        )
    }

    @Test
    fun `the lines of a text stay, and other signs that are none to see do not`() =
        assertMade(
            mapOf(
                "mailto:?body=a%0D%0Ab%0Ac%0Dd" to "mailto:?body=a%0D%0Ab%0D%0Ac%0D%0Ad",
                "mailto:?body=a%09b%00c%1Bd%7Fe%C2%85f" to "mailto:?body=a%09bcdef",
            ),
        )

    @Test
    fun `somebody who is no address makes the whole link useless`() {
        val nobody =
            listOf(
                "a",
                "@",
                "a@",
                "@example.com",
                "a@b@example.com",
                "a@example.com;b@example.com",
                "a@example..com",
                "a@.example.com",
                "a%20b@example.com",
                "a@example.com%20b",
                "a@example.com%0D%0ABcc:x@example.com",
                "a@example.com%0Ab@example.com",
                "a@example.com%00",
                "%22a,b%22@example.com",
                "Rose%20%3Ca@example.com%3E",
                "%3Ca@example.com%3E",
                "a@example.com%3Fbcc=x@example.com",
                "a%3Fbcc=x@example.com",
                "a%26bcc=x@example.com",
                "a%2562@example.com",
                "a%23@example.com",
                "a@ex\u0430mple.com",
                "a@%E2%80%AEexample.com",
                "${"a".repeat(300)}@example.com",
                "a@${"b.".repeat(10_000)}com",
            )
        for (one in nobody) {
            assertNull(one, mailOf("mailto:$one"))
            assertNull(one, mailOf("mailto:b@example.com,$one?subject=c"))
            assertNull(one, mailOf("mailto:b@example.com?cc=$one"))
            assertNull(one, mailOf("mailto:b@example.com?to=$one"))
        }
    }

    @Test
    fun `what is broken is read as far as it says anything`() =
        assertMade(
            mapOf(
                "mailto:" to null,
                "mailto:?" to null,
                "mailto:,%20,?cc=," to null,
                "mailto:a@example.com,?&&&=&subject" to "mailto:a@example.com",
                "mailto:?subject=a=b" to "mailto:?subject=a%3Db",
                "mailto:?subject=a?body=b" to "mailto:?subject=a%3Fbody%3Db",
                "mailto:?subject=100%25" to "mailto:?subject=100%25",
            ),
        )
}
