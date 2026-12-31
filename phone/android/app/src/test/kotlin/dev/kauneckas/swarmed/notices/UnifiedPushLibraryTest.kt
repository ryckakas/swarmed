package dev.kauneckas.swarmed.notices

import android.app.Application
import android.content.Context
import android.content.Intent
import androidx.core.content.edit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** What the push library is asked for, up to where it would go to Google. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class UnifiedPushLibraryTest {
    @get:Rule
    val phone = LibraryAlone()

    private val studio = Instance("one", A_REAL_KEY)
    private val mac = Instance("two", ANOTHER_REAL_KEY)

    private fun Intent.said() = action?.substringAfterLast('.') to getStringExtra("vapid")

    private fun <T> onPhone(does: () -> T): T = phone.keystore.isThere(does)

    @Test
    fun `each address is asked for with the host's own key, and of this app alone`() =
        onPhone {
            assertTrue(phone.library.register(studio))
            assertTrue(phone.library.register(mac))
            val expected = listOf("REGISTER" to A_REAL_KEY, "REGISTER" to ANOTHER_REAL_KEY)
            assertEquals(expected, phone.sent.map { it.said() })
            val own = RuntimeEnvironment.getApplication().packageName
            assertEquals(setOf(own), phone.sent.map { it.`package` }.toSet())
        }

    /** It would take a text that is no key for none, and then have pushes go through another's server. */
    @Test
    fun `without a true key nothing is asked for`() =
        onPhone {
            for (key in listOf(
                "",
                "no key",
                A_REAL_KEY.drop(1),
                "$A_REAL_KEY\n",
                "${A_REAL_KEY}a",
            )) {
                assertFalse(key, phone.library.register(Instance("one", key)))
            }
            assertEquals(emptyList<Intent>(), phone.sent)
        }

    @Test
    fun `asked again it asks for the same one`() =
        onPhone {
            assertEquals(phone.registers(studio), phone.registers(studio))
            assertNotEquals(phone.registers(studio), phone.registers(mac))
        }

    @Test
    fun `one that is over is ended, and one that never was does no harm`() =
        onPhone {
            val token = phone.registers(studio)
            phone.library.unregister("nobody's")
            phone.library.unregister(studio.name)
            assertEquals(
                "UNREGISTER",
                phone.sent
                    .last()
                    .said()
                    .first,
            )
            assertEquals(token, phone.sent.last().getStringExtra("token"))
            assertEquals(2, phone.sent.size)
            assertNotEquals("nothing is left of it", token, phone.registers(studio))
        }

    @Test
    fun `a Keystore that is away is no address, and no crash`() {
        assertFalse(phone.library.register(studio))
        assertEquals(emptyList<Intent>(), phone.sent)
    }

    @Test
    fun `the host's key goes once Google has heard, and what a killed app left at the start`() {
        val ofStudio = listOf("a", "b", "c").map(::keyOf)
        val others = setOf(keyOf("d"), "something else")
        phone.kept.edit {
            ofStudio.forEach { putString(it, A_REAL_KEY) }
            putString(keyOf("d"), ANOTHER_REAL_KEY)
            putString("something else", "stays")
        }
        phone.library.isOver("a")
        assertEquals(others + ofStudio.drop(1), phone.kept.all.keys)
        phone.library.keepsOnly(setOf(A_REAL_KEY, ANOTHER_REAL_KEY))
        assertEquals(others + ofStudio.drop(1), phone.kept.all.keys)
        phone.library.keepsOnly(setOf(ANOTHER_REAL_KEY))
        assertEquals(others, phone.kept.all.keys)
        phone.library.keepsOnly(emptySet())
        assertEquals(setOf("something else"), phone.kept.all.keys)
    }

    /** By the library's own names for it, of which a new version may have others. */
    @Test
    fun `what goes is what the library itself keeps of a host's key`() {
        listOf("a", "b").forEach { keepsItself(it, A_REAL_KEY) }
        keepsItself("c", ANOTHER_REAL_KEY)

        fun keys() =
            phone.kept.all.values
                .toList()
                .sortedBy { "$it" }
        assertEquals(listOf(A_REAL_KEY, A_REAL_KEY, ANOTHER_REAL_KEY), keys())
        phone.library.isOver("a")
        assertEquals(listOf(A_REAL_KEY, ANOTHER_REAL_KEY), keys())
        phone.library.keepsOnly(setOf(ANOTHER_REAL_KEY))
        assertEquals(listOf(ANOTHER_REAL_KEY), keys())
    }

    /** What the part of the library does that asks Google, right before it asks. */
    private fun keepsItself(
        token: String,
        key: String,
    ) {
        val utils = Class.forName("org.unifiedpush.android.embedded_fcm_distributor.Utils")
        val text = String::class.java
        utils
            .getMethod("saveVapid", Context::class.java, text, text)
            .invoke(
                utils.getField("INSTANCE")[null],
                RuntimeEnvironment.getApplication(),
                token,
                key,
            )
    }

    private fun keyOf(token: String) = "UP-embedded_fcm:vapid:$token"
}
