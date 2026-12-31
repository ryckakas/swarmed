package dev.kauneckas.swarmed.pairing

import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.Watch
import dev.kauneckas.swarmed.hosts.Hosts
import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.MadeUpRust
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.hosts.Phones
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Pair
import dev.kauneckas.swarmed.rust.PairFailed
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A pairing with the hosts of the app itself, over a phone that only acts as one. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class LinkAfterPairingTest {
    @get:Rule
    val folder = TemporaryFolder()

    private fun TestScope.watch(): Watch {
        val isThere = MutableStateFlow(true)
        return Watch(isThere, isThere, { MutableStateFlow(Network.There(1)) }, backgroundScope)
    }

    private fun TestScope.hosts(rust: Rust): KeptHosts {
        val phones = Phones(rust, MadeUpSafe(), "1")
        val wanted = watch().wanted
        return KeptHosts(folder.root, phones, { 0 }, backgroundScope, wanted, MadeUpSafe())
    }

    private fun TestScope.pairer(
        rust: Rust,
        hosts: Hosts,
    ) = Pairer(rust, hosts, ScriptedScanner(), watch(), "Pixel 9", backgroundScope)

    @Test
    fun `a paired host has its link again after a try that failed, and nothing closes it`() =
        runTest(UnconfinedTestDispatcher()) {
            val made = MadeUpRust()
            val rust = HearsWhatIsSaid(made)
            val hosts = hosts(rust)
            val pairer = pairer(rust, hosts)
            pairer.paste(Pasted.Text("a code"))
            pairer.nameHost()
            assertTrue("${hosts.shown.value}", hosts.shown.value is Shown.OnHost)

            rust.hears = CompletableDeferred(PairFailed.NotKnown)
            pairer.paste(Pasted.Text("a code"))
            assertTrue((pairer.step.value as Step.Over).canTryAgain)

            val up = Standing.Up(Welcome("0.4.40", listOf(1u), null), Way.Relay)
            made.links.single().says(up)
            assertEquals(up, (hosts.shown.value as Shown.OnHost).link.value)
        }

    /** What the host's screen says of [Standing.Stopped] hangs on this: that it never lasts. */
    @Test
    fun `a link is stopped only until a try with its host has let go of the phone`() =
        runTest(UnconfinedTestDispatcher()) {
            val rust = HearsWhatIsSaid(MadeUpRust())
            val hosts = hosts(rust)
            val pairer = pairer(rust, hosts)
            pairer.paste(Pasted.Text("a code"))
            pairer.nameHost()

            // The user leaves while the host is called, or it ends in one of the ways it can.
            for (heard in listOf(null, PairFailed.Used, PairFailed.NotKnown, Pair.Known)) {
                val closed = CompletableDeferred<Unit>()
                rust.closed = closed
                rust.hears = CompletableDeferred()
                pairer.paste(Pasted.Text("a code"))
                assertEquals(Standing.Stopped, (hosts.shown.value as Shown.OnHost).link.value)
                if (heard == null) pairer.back() else rust.hears.complete(heard)
                closed.complete(Unit)
                val now = (hosts.shown.value as Shown.OnHost).link.value
                assertEquals("$heard", Standing.Reaching(null), now)
                pairer.back()
            }
        }
}

/** Reads every text as the code of one host, from which each phone hears what a test says. */
private class HearsWhatIsSaid(
    private val made: MadeUpRust,
) : Rust by made {
    var hears = CompletableDeferred<Pair>(Pair.Known)

    /** Whether a phone that is closed has told its host. */
    var closed = CompletableDeferred(Unit)

    override fun code(text: String) = CodeRead.Read(MadeUpCode(1))

    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone {
        val phone = made.phone(key, appVersion)
        return object : Phone by phone {
            override suspend fun pair(
                code: Code,
                name: String,
            ): Pair {
                phone.pair(code, name)
                return hears.await()
            }

            override suspend fun close() {
                phone.close()
                closed.await()
            }
        }
    }
}
