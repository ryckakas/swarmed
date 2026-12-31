package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.notices.BeforeTheProof
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.ReachFailed
import dev.kauneckas.swarmed.rust.Side
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CompletableJob
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import kotlin.time.Duration.Companion.days
import kotlin.time.Duration.Companion.hours

/** The one call to a host while nobody has the app before them: over what, to whom, and until when. */
@OptIn(ExperimentalCoroutinesApi::class, BeforeTheProof::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class AtRestTest : StartsHosts() {
    private val to =
        PushRegistration("the way here", "the host's", "for them", "secret", emptySet())
    private val stop: CompletableJob = Job()

    /** Android starts the app for the job, with these hosts on the phone and the last one shown. */
    private fun closed(does: suspend TestScope.(Started) -> Unit) =
        started { before ->
            before.pairs(studio)
            before.pairs(mac, "Mac")
            isUp(false)
            does(Started(this))
        }

    private fun isUp(isUp: Boolean) {
        val before = wanted.value
        val visits = before.visits + if (isUp) 1 else 0
        wanted.value = Wanted(isUp, before.times + 1, visits)
    }

    /** The user comes, as [dev.kauneckas.swarmed.Watch] has it where Android's last word was that. */
    private fun isOpenOffline() {
        val before = wanted.value
        wanted.value = Wanted(isUp = false, before.times + 1, before.visits + 1, isOpen = true)
    }

    private fun TestScope.tells(
        app: Started,
        code: MadeUpCode,
        stop: Job = this@AtRestTest.stop,
    ): Deferred<PushDone> =
        async { app.hosts.atRest.tells(code.id(), to, stop) }.also { runCurrent() }

    private suspend fun assertCame(
        why: AskFailed,
        call: Deferred<PushDone>,
        says: String = "$why",
    ) = assertEquals(says, why, (call.await() as PushFailed.Asked).why)

    private val Started.openPhones get() = rust.phones.count { it.isOpen }

    @Test
    fun `the host that is shown is told over the link that rests there, which rests on`() =
        closed { app ->
            val told = mutableListOf<PushRegistration>()
            app.rust.toldAtRest = { _, what -> PushDone.Done.also { told += what } }
            val link = app.rust.links.single()
            assertSame(PushDone.Done, tells(app, mac).await())
            assertEquals(listOf(mac.id()), app.rust.calledAtRest)
            assertSame(to, told.single())
            assertSame("no other link", link, app.rust.links.single())
            assertTrue(link.rests)
            assertEquals(1, app.rust.phones.size)
            assertEquals("nothing is open", 0, app.openPhones)
            assertEquals(
                null,
                app.onHost.link.value
                    .let { (it as Standing.Reaching).why },
            )

            isUp(true)
            runCurrent()
            assertEquals("the same one is tried", listOf("try"), link.looks)
        }

    @Test
    fun `any other host has a link for this call alone, and the phone is given back after it`() =
        closed { app ->
            app.rust.toldAtRest = { _, _ -> PushFailed.Asked(AskFailed.Refused(503, "later")) }
            val shown = app.rust.links.single()
            val came = tells(app, studio).await() as PushFailed.Asked
            assertEquals(503, (came.why as AskFailed.Refused).status)
            runCurrent()
            assertEquals(listOf(studio.id()), app.rust.calledAtRest)
            assertSame("the shown one has its own still", shown, app.rust.links.single())
            assertEquals(emptyList<String>(), shown.looks)
            assertEquals(
                "closed",
                1,
                app.rust.phones
                    .last()
                    .closed,
            )
            assertEquals(0, app.openPhones)
            assertNotNull("and nothing of it is lost", studio.kept()?.key)
        }

    @Test
    fun `all of them at once, each by its own phone`() =
        closed { app ->
            app.pairs(MadeUpCode(3), "Den")
            val next = Started(this)
            val calls = listOf(studio, mac, MadeUpCode(3)).map { tells(next, it) }
            assertEquals(3, next.rust.calledAtRest.size)
            assertEquals(3, next.openPhones)
            stop.complete()
            for (call in calls) assertCame(AskFailed.NotSent, call)
            runCurrent()
            assertEquals(0, next.openPhones)
        }

    @Test
    fun `while the app is before the user nobody is called, whether shown or not`() =
        started { app ->
            app.pairs(studio)
            app.pairs(mac, "Mac")
            runCurrent()
            val calls = app.rust.calls.toList()
            for (code in listOf(studio, mac)) assertCame(AskFailed.NotSent, tells(app, code))
            assertEquals(emptyList<HostId>(), app.rust.calledAtRest)
            assertEquals("nothing is made for it", calls, app.rust.calls)
        }

    /** Android may have a network for the job, while the last that the app heard is that there is none. */
    @Test
    fun `nor is anybody called while the app is open without a network`() =
        closed { app ->
            val calls = app.rust.calls.toList()
            isOpenOffline()
            for (code in listOf(studio, mac)) assertCame(AskFailed.NotSent, tells(app, code))
            assertEquals(emptyList<HostId>(), app.rust.calledAtRest)
            assertEquals("nothing is made for it", calls, app.rust.calls)
        }

    @Test
    fun `without a network each call ends too as the user comes, and no link is tried for it`() =
        closed { app ->
            val calls = listOf(studio, mac).map { tells(app, it) }
            assertEquals(2, app.openPhones)
            isOpenOffline()
            runCurrent()
            assertTrue("at once", calls.all { it.isCompleted })
            for (call in calls) assertCame(AskFailed.NotSent, call)
            runCurrent()
            assertEquals(0, app.openPhones)
            val link = app.rust.links.single()
            assertEquals("it rests on", emptyList<String>(), link.looks)
        }

    @Test
    fun `as the user comes each call ends, and the app's own link is tried`() =
        closed { app ->
            // What ends its link under it loses what the call itself knows.
            app.rust.hasLetIn = true
            for (hasGoneOut in listOf(false, true)) {
                isUp(false)
                runCurrent()
                app.rust.hasGoneOut = hasGoneOut
                val calls = listOf(studio, mac).map { tells(app, it) }
                val link = app.rust.links.first()
                assertEquals(2, app.openPhones)
                isUp(true)
                runCurrent()
                val why = if (hasGoneOut) AskFailed.NoAnswer else AskFailed.NotSent
                for (call in calls) assertCame(why, call)
                assertEquals("try", link.looks.last())
                assertSame("only the shown one", link, app.rust.links.single())
                assertEquals(1, app.openPhones)
            }
        }

    /** A phone does one thing at a time. The call may have it no longer than the user needs it. */
    @Test
    fun `whoever shows the host during its call has the phone, and keeps it`() =
        closed { app ->
            val call = tells(app, studio)
            val before = app.rust.phones.last()
            isUp(true)
            app.hosts.show(studio.id())
            runCurrent()
            assertCame(AskFailed.NotSent, call)
            runCurrent()
            val link = app.rust.links.single()
            assertEquals(studio.id(), HostId(link.host.id))
            assertFalse(link.beganAtRest)
            assertSame("by the same phone", before, app.rust.phones.last())
            assertTrue("which nobody closed", before.isOpen)
        }

    @Test
    fun `as Android stops the job it is over at once, and says how far it got`() =
        closed { app ->
            // What ends its link under it loses what the call itself knows.
            app.rust.hasLetIn = true
            for ((hasGoneOut, why) in listOf(
                false to AskFailed.NotSent,
                true to AskFailed.NoAnswer,
            )) {
                val stop = Job()
                app.rust.hasGoneOut = hasGoneOut
                val calls = listOf(studio, mac).map { tells(app, it, stop) }
                assertFalse(calls.any { it.isCompleted })
                stop.complete()
                for (call in calls) assertCame(why, call)
                runCurrent()
                assertEquals(0, app.openPhones)
                assertEquals("the shown one rests on", 1, app.rust.links.size)
            }
            app.rust.hasGoneOut = false
            assertCame(
                AskFailed.NotSent,
                tells(app, mac, Job().apply { complete() }),
                "stopped before",
            )
        }

    @Test
    fun `where nobody waits for it any more it goes on in no way`() =
        closed { app ->
            for (code in listOf(studio, mac)) {
                val call = tells(app, code)
                assertEquals(1, app.openPhones)
                call.cancelAndJoin()
                runCurrent()
                assertEquals(0, app.openPhones)
                assertEquals(1, app.rust.links.size)
            }
            // Before it has even begun, while the hosts are still being read.
            val next = Started(this)
            val call = async { next.hosts.atRest.tells(studio.id(), to, stop) }
            call.cancelAndJoin()
            runCurrent()
            assertEquals(0, next.openPhones)
            assertEquals(1, next.rust.links.size)
        }

    @Test
    fun `a host that is being paired with is not called, and a pairing ends its call`() =
        closed { app ->
            val attempt = app.tries(studio)
            assertCame(AskFailed.NotSent, tells(app, studio))
            assertEquals(emptyList<HostId>(), app.rust.calledAtRest)
            attempt.failed(PairFailed.Refused)
            runCurrent()

            val call = tells(app, studio)
            val again = app.tries(studio)
            again.phone.pair(studio, "a phone")
            runCurrent()
            assertCame(AskFailed.NotSent, call)
            runCurrent()
            assertTrue("the try has the phone", (again.phone as MadeUpPhone).isOpen)
            again.numberCame("Studio")
            again.paired()
            runCurrent()
            assertNotNull(studio.kept()?.key)
        }

    @Test
    fun `one that cannot be called is not, and another go would not help`() =
        closed { app ->
            app.hosts.unpair(studio.id())
            assertCame(AskFailed.NotDone, tells(app, studio), "removed")
            assertCame(AskFailed.NotDone, tells(app, MadeUpCode(3)), "never paired")
            app.rust.links
                .single()
                .says(revoked)
            runCurrent()
            assertCame(AskFailed.NotDone, tells(app, mac), "forgotten")
            assertEquals(emptyList<HostId>(), app.rust.calledAtRest)
        }

    @Test
    fun `nor is one whose key or whose file cannot be read, and nothing of it goes`() =
        closed { before ->
            safe.opens = false
            val app = Started(this)
            assertTrue(app.shown is Shown.KeyUnreadable)
            for (code in listOf(studio, mac)) assertCame(AskFailed.NotDone, tells(app, code))
            safe.opens = true
            assertEquals(2, entries().count { it.key != null })

            val file = File(folder, "${studio.id().hashed()}.json")
            file.writeText("{")
            val next = Started(this)
            assertCame(AskFailed.NotDone, tells(next, studio))
            assertEquals("{", file.readText())
            assertEquals(emptyList<HostId>(), app.rust.calledAtRest + next.rust.calledAtRest)
            assertEquals(2, before.hosts.all.value.size)
        }

    /** The link that is kept hears it too, and so does the app by the host's last push. */
    @Test
    fun `a host that says not paired is not forgotten by that`() =
        closed { app ->
            val files = entries().map { it.written() }
            app.rust.toldAtRest = { _, _ -> PushFailed.Asked(AskFailed.NotPaired) }
            for (code in listOf(studio, mac)) assertCame(AskFailed.NotPaired, tells(app, code))
            runCurrent()
            assertEquals(files, entries().map { it.written() })
            assertEquals(Standing.Reaching(null), app.onHost.link.value)
        }

    @Test
    fun `a host that is forgotten by its last push meanwhile leaves no phone`() =
        closed { app ->
            for ((code, name) in listOf(studio to "one", mac to "two")) {
                app.hosts.hasNotices(code, name)
                val call = tells(app, code)
                app.hosts.notPaired(code.id(), name)
                runCurrent()
                assertCame(AskFailed.NotSent, call)
                assertEquals(0, app.openPhones)
                assertNull(code.kept()?.key)
            }
        }

    /** Only the user's next visit has that link made anew. */
    @Test
    fun `a host whose link is over can be told all the same`() =
        closed { app ->
            isUp(true)
            runCurrent()
            val over = Standing.Over(ReachFailed.VersionsDoNotFit(Side.App, "0.9.1", listOf(3u)))
            app.rust.links
                .single()
                .says(over)
            runCurrent()
            isUp(false)
            runCurrent()
            app.rust.toldAtRest = { _, _ -> PushDone.Done }
            assertSame(PushDone.Done, tells(app, mac).await())
            assertEquals("and is shown as before", over, app.onHost.link.value)
            isUp(true)
            runCurrent()
            assertEquals("another link", 1, app.rust.links.size)
            assertTrue(app.onHost.link.value is Standing.Reaching)
        }

    /** What a call says is of no pairing, and of no time. */
    @Test
    fun `a call says nothing of when the host was reached`() =
        closed { app ->
            val before = app.onHost.host.reached
            now += 1.days.inWholeMilliseconds + 1.hours.inWholeMilliseconds
            app.rust.toldAtRest = { _, _ -> PushDone.Done }
            for (code in listOf(studio, mac)) tells(app, code).await()
            assertEquals(before, app.onHost.host.reached)
        }
}
