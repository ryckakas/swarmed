package dev.kauneckas.swarmed.pairing

import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.MadeUpRust
import dev.kauneckas.swarmed.hosts.MadeUpSafe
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
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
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

    @Test
    fun `a paired host has its link again after a try that failed, and nothing closes it`() =
        runTest(UnconfinedTestDispatcher()) {
            val made = MadeUpRust()
            val rust = HearsWhatIsSaid(made)
            val hosts = KeptHosts(folder.root, MadeUpSafe(), rust, "1", { 0 }, backgroundScope)
            val inFront = MutableStateFlow(true)
            val pairer =
                Pairer(rust, hosts, ScriptedScanner(), inFront, "Pixel 9", backgroundScope)
            pairer.paste(Pasted.Text("a code"))
            pairer.nameHost()
            assertTrue("${hosts.shown.value}", hosts.shown.value is Shown.OnHost)

            rust.hears = PairFailed.NotKnown
            pairer.paste(Pasted.Text("a code"))
            assertTrue((pairer.step.value as Step.Over).canTryAgain)

            val up = Standing.Up(Welcome("0.4.40", null), Way.Relay)
            made.links.single().says(up)
            assertEquals(up, (hosts.shown.value as Shown.OnHost).link.value)
        }
}

/** Reads every text as the code of one host, from which each phone hears what a test says. */
private class HearsWhatIsSaid(
    private val made: MadeUpRust,
) : Rust by made {
    var hears: Pair = Pair.Known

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
                return hears
            }
        }
    }
}
