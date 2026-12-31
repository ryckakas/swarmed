package dev.kauneckas.swarmed.notices

import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.HostsOfATest
import dev.kauneckas.swarmed.hosts.NOBODY
import dev.kauneckas.swarmed.hosts.loadedRust
import dev.kauneckas.swarmed.hosts.soon
import dev.kauneckas.swarmed.page.holding
import dev.kauneckas.swarmed.page.mark
import dev.kauneckas.swarmed.page.until
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.GeneralSecurityException

/**
 * Pushes with a real Keystore and by Android's own broadcast, and that no test on a device asks Google for
 * them.
 */
@RunWith(AndroidJUnit4::class)
class PushesOnAndroidTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val log get() = (app.pushes as PushesToNobody).log
    private val library = LibraryKnows(app)
    private val own = HostsOfATest(app)
    private val instance = Instance(mark(), "the key of nobody")

    @After
    fun tearDown() {
        library.forgets()
        own.end()
    }

    @Test
    fun from_its_start_on_the_app_has_another_library_than_the_one_that_asks_google() {
        assertTrue("${app.pushes.javaClass}", app.pushes is PushesToNobody)
        until("the app has started") { log.isNotEmpty() }
        assertTrue(log.first(), log.first().startsWith("keeps only"))
    }

    @Test
    fun a_push_reaches_the_app_and_its_instance_is_given_up_where_no_host_has_it() {
        val push =
            Intent("org.unifiedpush.android.connector.MESSAGE")
                .setPackage(app.packageName)
                .putExtra("token", library.knows(instance))
                .putExtra("bytesMessage", recorded("sample"))
        app.sendBroadcast(push)
        until("the instance is given up") { "unregister ${instance.name}" in log }
    }

    @Test
    fun what_a_host_encrypted_opens_with_the_phone_s_key_and_only_whole() {
        library.knows(instance)
        val keys = library.keysOf(instance)
        val says = recorded("needs-you")
        val push = encryptedAsAHost(says, keys.pubKey, keys.auth)
        assertArrayEquals(says, library.opens(instance, push))
        push[push.lastIndex] = (push.last() + 1).toByte()
        assertThrows(GeneralSecurityException::class.java) { library.opens(instance, push) }
    }

    @Test
    fun an_address_is_on_the_phone_only_encrypted_and_the_next_start_reads_it() =
        soon {
            val rust = app.loadedRust()
            val secrets = List(3) { mark() }
            val (where, key, secret) = secrets
            val address = PushAddress("https://push.example/$where", key, secret)
            val place = Place(instance, address, HostHas.Yes, emptySet())
            val disk =
                own
                    .paired(rust, "Studio")
                    .notices
                    .all()
                    .getValue(NOBODY)
            assertTrue(disk.change { KeptNotices(isOn = true, place = place) })
            for (each in secrets) assertEquals(emptyList<File>(), app.holding(each))
            assertEquals("the search finds what is there", 1, app.holding(instance.name).size)

            val next =
                own
                    .start(rust)
                    .notices
                    .all()
                    .getValue(NOBODY)
            val read =
                next.now.value.place
                    ?.address
            assertTrue(checkNotNull(read) { "it was not read" }.isSameAs(address))
        }
}
