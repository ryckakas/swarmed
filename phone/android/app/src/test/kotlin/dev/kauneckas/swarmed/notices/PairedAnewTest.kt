package dev.kauneckas.swarmed.notices

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.lock.StartsAgain
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * A host that is paired anew after the phone lost its key for it, from the pairing to the words beside
 * its switch. That stays on, and says no more than how things stand.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class, qualifiers = "w411dp-h891dp-port-notnight")
internal class PairedAnewTest : StartsApp() {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val app = ApplicationProvider.getApplicationContext<StartsAgain>()
    private val host = MadeUpHost(MadeUpGoogle())

    /** The host was all set up, and the key that the phone had for it opens nothing any more. */
    private fun ranBefore() =
        runTest {
            safe.replacesKey()
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            before.pairs()
            val address = PushAddress("the address of before", "its key", "its secret")
            val place = Place(Instance("of before", A_KEY), address, HostHas.Yes, emptySet())
            val disk =
                before.hosts.notices
                    .all()
                    .getValue(studio.id())
            assertTrue(disk.change { KeptNotices(isOn = true, place = place) })
        }

    private fun words(): String {
        compose.waitForIdle()
        return compose
            .onNode(isToggleable())
            .fetchSemanticsNode()
            .config[SemanticsProperties.Text]
            .last()
            .text
    }

    private fun looksAtTheHost() {
        val list = checkNotNull(app.running.value).list
        compose.runOnUiThread {
            list.open()
            list.look(list.all.value.single())
        }
        compose.waitForIdle()
    }

    private fun pairs() =
        runBlocking {
            val attempt = (app.hosts.ready(studio) as Ready.Go).attempt
            attempt.numberCame("Studio")
            assertTrue(attempt.paired() is Saved.Yes)
        }

    private fun isLinked() {
        val link = app.madeUp.links.single()
        link.notices = host.by(Life())
        link.answers = { Asked.Answered(ui.answers((it.what as Request.What.File).path)) }
        link.says(up)
    }

    private fun addressComes() =
        runBlocking {
            val (_, name) =
                app.google.log
                    .single { it.startsWith("register") }
                    .split(' ')
            val address = PushAddress("the new address", "another key", "another secret")
            checkNotNull(app.running.value).notices.hears.address(name, address)
        }

    @Test
    fun `its switch is on only once the host has the address of the new pairing`() {
        ranBefore()
        app.locked.hasScreenLock = false
        app.starts()
        ActivityScenario.launch(MainActivity::class.java).use {
            assertTrue(app.hosts.shown.value is Shown.KeyUnreadable)
            pairs()
            looksAtTheHost()
            assertEquals("This is set up when Studio next connects.", words())

            isLinked()
            assertEquals("Setting up…", words())
            val isTold = CompletableDeferred<PushDone?>()
            host.registers = { isTold.await() }
            addressComes()
            assertEquals("the host has not taken it yet", "Setting up…", words())
            assertNull(host.registered)

            isTold.complete(null)
            assertEquals("On. This phone tells you", words().take(24))
            assertEquals("the new address", host.registered?.address)
        }
    }
}
