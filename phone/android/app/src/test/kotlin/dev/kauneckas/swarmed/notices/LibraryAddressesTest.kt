package dev.kauneckas.swarmed.notices

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** The library answers by a broadcast or never, and whoever asks hears of it here. */
@OptIn(ExperimentalCoroutinesApi::class)
class LibraryAddressesTest {
    private val library = ScriptedPushes()
    private val one = Instance("one", A_KEY)
    private val two = Instance("two", A_KEY)
    private val got = AddressGot.Got(PushAddress("an address", "its key", "its secret"))

    private fun TestScope.addresses() =
        LibraryAddresses({ library }, StandardTestDispatcher(testScheduler))

    @Test
    fun `each hears what came for its own instance`() =
        runTest {
            val addresses = addresses()
            val first = async { addresses.address(one) }
            val second = async { addresses.address(two) }
            runCurrent()
            assertTrue(addresses.answered("two", AddressGot.NoPlayServices))
            assertTrue(addresses.answered("one", got))
            assertSame(got, first.await())
            assertSame(AddressGot.NoPlayServices, second.await())
        }

    @Test
    fun `an answer that is there before the library has returned is heard`() =
        runTest {
            val addresses = addresses()
            library.answers = { addresses.answered(it.name, got) }
            assertSame(got, addresses.address(one))
        }

    @Test
    fun `without an answer it comes to an end, and what comes after that is for nobody`() =
        runTest {
            val addresses = addresses()
            assertSame(AddressGot.NotReached, addresses.address(one))
            assertEquals(LibraryAddresses.LONGEST.inWholeMilliseconds, currentTime)
            assertFalse(addresses.answered("one", got))
        }

    @Test
    fun `a library that cannot ask is not waited for`() =
        runTest {
            library.isWell = false
            assertSame(AddressGot.NotReached, addresses().address(one))
            assertEquals(0, currentTime)
        }

    @Test
    fun `whoever waited and went takes no answer from who asks after them`() =
        runTest {
            val addresses = addresses()
            val gone = launch { addresses.address(one) }
            runCurrent()
            val again = async { addresses.address(one) }
            runCurrent()
            gone.cancel()
            runCurrent()
            assertTrue(addresses.answered("one", got))
            assertSame(got, again.await())
        }

    @Test
    fun `what is given up is ended by its name`() =
        runTest {
            val addresses = addresses()
            addresses.giveUp(one)
            addresses.forgets("another")
            assertEquals(listOf("unregister one", "unregister another"), library.log)
        }
}
