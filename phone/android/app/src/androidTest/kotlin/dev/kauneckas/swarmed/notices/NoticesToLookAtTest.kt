package dev.kauneckas.swarmed.notices

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.hosts.CodeOfNobody
import dev.kauneckas.swarmed.hosts.NOBODY
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.loadedRust
import dev.kauneckas.swarmed.hosts.soon
import dev.kauneckas.swarmed.page.tell
import dev.kauneckas.swarmed.page.until
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Leaves a notice on the phone for somebody who wants to see one: locked, or as it is pressed. **It does
 * nothing unless the run names a recorded push** that has something to show, by what its file is called
 * after `host-push-`:
 *
 * ```sh
 * adb -s <serial> shell am instrument -w -e stays needs-you \
 *     -e class dev.kauneckas.swarmed.notices.NoticesToLookAtTest \
 *     dev.kauneckas.swarmed.dev.test/androidx.test.runner.AndroidJUnitRunner
 * ```
 *
 * - **It goes the whole way,** from Android's broadcast through the library and the app's own files. So the
 *   test build itself is paired with [NOBODY] after it, and has what a backup must not take. Remove it
 *   before the other tests run.
 * - **The notice outlives the run,** which ends the app but does not stop it for good. Whoever presses it
 *   then opens the app as it is, with the real push library. That asks Google for nothing: only a host
 *   that answers has it do so.
 */
@RunWith(AndroidJUnit4::class)
class NoticesToLookAtTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp
    private val library = LibraryKnows(app)
    private val instance = Instance("to look at", "the key of nobody")

    @Test
    fun what_a_recorded_push_shows_stays_there() {
        val push = InstrumentationRegistry.getArguments().getString("stays")
        if (push == null) {
            tell("NOT DONE here: a notice that stays, since the run names no push for it")
            return
        }
        val notices = NoticesOfNobody(app)
        notices.mayCome()
        soon {
            val disk = pairs()
            val token = library.knows(instance)
            val keys = library.keysOf(instance)
            val address = PushAddress("https://push.example/nobody", keys.pubKey, keys.auth)
            val place = Place(instance, address, HostHas.Yes, emptySet())
            // As new, so that any push may come after any other.
            check(disk.change { KeptNotices(isOn = true, place = place) }) { "it is not kept" }
            notices.allGo()
            app.isPushed(token, encryptedAsAHost(recorded(push), keys.pubKey, keys.auth))
            until("$push is shown") { notices.onScreen().isNotEmpty() }
        }
    }

    /** The app itself, which nobody else may be paired with. */
    private suspend fun pairs(): NoticesDisk {
        val hosts =
            app.running
                .filterNotNull()
                .first()
                .hosts
        val attempt = (hosts.ready(CodeOfNobody(app.loadedRust())) as Ready.Go).attempt
        check(hosts.all.value.all { it.id == NOBODY }) { "the app is paired with somebody's host" }
        attempt.numberCame("Studio")
        check(attempt.paired() is Saved.Yes) { "the phone is not paired" }
        return hosts.notices.all().getValue(NOBODY)
    }
}
