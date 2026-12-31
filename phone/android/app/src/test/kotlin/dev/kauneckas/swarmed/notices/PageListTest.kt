package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.page.StillWaits
import dev.kauneckas.swarmed.page.UP
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Test

/** When what a page says of the sessions that wait counts for the notices, and when no more. */
@OptIn(ExperimentalCoroutinesApi::class)
class PageListTest {
    private val studio = host(7)
    private val mac = host(8)
    private val link = MutableStateFlow<Standing?>(UP)
    private val shown = MutableStateFlow<Shown>(Shown.OnHost(studio, link))
    private val waits = MutableStateFlow<StillWaits?>(null)
    private val inUse = MutableStateFlow(true)

    private fun host(id: Byte) =
        KnownHost(HostId(ByteArray(32) { id }), "a host", HostColour.Blue, Stands.Paired)

    private fun TestScope.list(): PageList =
        PageList(shown, waits, inUse, backgroundScope).also { runCurrent() }

    private fun TestScope.says(
        vararg sessions: Long,
        host: KnownHost = studio,
    ) {
        waits.value = StillWaits(host.id, sessions.toSet())
        runCurrent()
    }

    @Test
    fun `it counts while the user has the app before them and the host is connected`() =
        runTest {
            val list = list()
            assertNull(list.of(studio.id))
            says(12, 15)
            assertEquals(setOf(12L, 15L), list.of(studio.id))
            assertNull("of no other", list.of(mac.id))
            inUse.value = false
            runCurrent()
            assertNull(list.of(studio.id))
            inUse.value = true
            runCurrent()
            assertEquals("the link was up all the time", setOf(12L, 15L), list.of(studio.id))
        }

    @Test
    fun `after another link it counts only once the page has said it over that one`() =
        runTest {
            val list = list()
            says(12)
            link.value = Standing.Reaching(null)
            runCurrent()
            assertNull(list.of(studio.id))
            link.value = UP
            runCurrent()
            assertNull(list.of(studio.id))
            says(12)
            assertEquals(setOf(12L), list.of(studio.id))
        }

    @Test
    fun `it is over with the host that is shown, also as that is shown again`() =
        runTest {
            val list = list()
            says(12)
            shown.value = Shown.OnHost(mac, MutableStateFlow(UP))
            runCurrent()
            assertNull(list.of(studio.id))
            says(9, host = studio)
            assertNull("a page that is late", list.now.value)
            says(9, host = mac)
            assertEquals(setOf(9L), list.of(mac.id))
            shown.value = Shown.OnHost(studio, MutableStateFlow(UP))
            runCurrent()
            assertNull(list.now.value)
        }

    @Test
    fun `another name for the host changes nothing, and what is said again is heard again`() =
        runTest {
            val list = list()
            says(12)
            shown.value = Shown.OnHost(studio.copy(name = "Den"), link)
            runCurrent()
            val before = list.now.value
            assertEquals(setOf(12L), before?.sessions)
            says(12)
            assertNotSame(before, list.now.value)
        }
}
