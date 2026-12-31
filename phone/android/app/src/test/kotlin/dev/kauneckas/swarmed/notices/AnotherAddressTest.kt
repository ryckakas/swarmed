package dev.kauneckas.swarmed.notices

import android.app.Application
import dev.kauneckas.swarmed.rust.Pushed
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the push service says of an address, and when a host is to be told that by a job. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class AnotherAddressTest : StartsNotices() {
    private val google = ScriptedPushes()
    private val one = PushAddress("one", "a key", "a secret")
    private val two = PushAddress("two", "a key", "a secret")

    /** What the disk had for the job, each time that one was due. */
    private val due = mutableListOf<String?>()
    private var hangs = false
    private val follows =
        HearsPushes.Follows(forgottenGo = { error("no host is forgotten") }) {
            due += place()?.address?.address
            if (hangs) awaitCancellation()
        }

    private fun place() =
        disks
            .getValue(studio.id)
            .now.value.place

    private fun has(place: Place) {
        val kept = KeptNotices(isOn = true, place = place)
        disks.getValue(studio.id).now.value = kept
        due.clear()
    }

    private fun addresses(beside: CoroutineDispatcher = Dispatchers.Unconfined) =
        LibraryAddresses({ google }, beside)

    private fun by(
        addresses: LibraryAddresses = addresses(),
        beside: CoroutineDispatcher = Dispatchers.Unconfined,
    ) = HearsPushes(
        kept = hosts.notices,
        addresses = addresses,
        reads = { Pushed.Unknown },
        shows = shows(),
        follows = follows,
        beside = beside,
    )

    private val its = Instance(studio.instance(), A_KEY)
    private val new = Place(its, one)

    @Test
    fun `a host that is still to be told an address is told it by the job, and no other is`() =
        runTest {
            val mayHave = Place(its, one, HostHas.Perhaps)
            val refused = Place(its, one, refused = Refused(emptySet(), "1"))
            val cases =
                listOf(
                    Triple("another", new.taken(emptySet()), two) to listOf("two"),
                    Triple("the first", Place(its), one) to listOf("one"),
                    Triple("the one that it was not told yet", new, one) to listOf("one"),
                    Triple("the one that it has", new.taken(emptySet()), one) to emptyList(),
                    Triple("one that only it can speak of", mayHave, one) to emptyList(),
                    Triple("another in place of that", mayHave, two) to listOf("two"),
                    Triple("one that it refused", refused, one) to emptyList(),
                    Triple("another in place of that", refused, two) to listOf("two"),
                    Triple("where nothing can come any more", new.spent(), two) to emptyList(),
                    Triple("none any more", new, null) to emptyList(),
                )
            for ((case, expected) in cases) {
                val (says, before, now) = case
                has(before)
                by().address(its.name, now)
                assertEquals(says, expected, due)
            }
            assertEquals("nothing is given up", emptyList<String>(), google.log)
        }

    @Test
    fun `what the disk does not take is told by no job`() =
        runTest {
            has(new)
            disks.getValue(studio.id).isFull = true
            by().address(its.name, two)
            assertEquals(emptyList<String>(), due)
            assertEquals("one", place()?.address?.address)
        }

    @Test
    fun `an address of an instance that is over is told by no job`() =
        runTest {
            has(new)
            by().address("another instance", two)
            disks.getValue(studio.id).now.value = KeptNotices()
            by().address(its.name, two)
            assertEquals(emptyList<String>(), due)
            assertEquals(
                listOf("unregister another instance", "unregister ${its.name}"),
                google.log,
            )
        }

    /** Somebody turned the notices on, and leaves the app at once: the link that was to tell it is gone. */
    @Test
    fun `an address that somebody waits for is on the disk and due, also once they are gone`() =
        runTest {
            val addresses = addresses(StandardTestDispatcher(testScheduler))
            has(Place(its))
            val waits = async { addresses.address(its) }
            runCurrent()
            by(addresses).address(its.name, one)
            assertEquals(listOf("one"), due)
            assertSame(one, (waits.await() as AddressGot.Got).address)

            has(Place(its))
            val goes = launch { addresses.address(its) }
            runCurrent()
            by(addresses).address(its.name, two)
            goes.cancel()
            runCurrent()
            assertTrue(goes.isCancelled)
            assertEquals(listOf("two"), due)
        }

    /** They tell the host, and have the disk say before that it may have the address. */
    @Test
    fun `that it is due is found before whoever waited for the address goes on with it`() =
        runTest {
            val atOnce = UnconfinedTestDispatcher(testScheduler)
            val addresses = addresses(atOnce)
            has(Place(its))
            val goesOn =
                launch(atOnce) {
                    addresses.address(its)
                    studio.disk().change { it.with(place = it.place?.beingTold()) }
                }
            by(addresses).address(its.name, one)
            goesOn.join()
            assertEquals(HostHas.Perhaps, place()?.hostHas)
            assertEquals(listOf("one"), due)
        }

    @Test
    fun `whoever waits for the address hears of it also where the time of the broadcast is up`() =
        runTest {
            val addresses = addresses(StandardTestDispatcher(testScheduler))
            has(Place(its))
            val waits = async { addresses.address(its) }
            runCurrent()
            hangs = true
            val brings = launch { by(addresses).address(its.name, one) }
            runCurrent()
            assertTrue(brings.isActive)
            brings.cancel()
            assertSame(one, (waits.await() as AddressGot.Got).address)
        }

    @Test
    fun `that there is no address has nothing told`() =
        runTest {
            val addresses = addresses(StandardTestDispatcher(testScheduler))
            for (got in listOf(AddressGot.NotReached, AddressGot.NoPlayServices)) {
                has(Place(its))
                val waits = async { addresses.address(its) }
                runCurrent()
                by(addresses).failed(its.name, got)
                assertSame(got, waits.await())
                assertEquals(emptyList<String>(), due)
            }
        }
}
