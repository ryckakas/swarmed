package dev.kauneckas.swarmed.page

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Rule
import org.junit.rules.TemporaryFolder
import kotlin.time.Duration.Companion.hours

/** The app over a scripted host, in a folder of its own for each test. */
@OptIn(ExperimentalCoroutinesApi::class)
open class StartsUi {
    @get:Rule
    val temporary = TemporaryFolder()

    val one = MadeUpUi("one")
    val two = MadeUpUi("two")
    val three = MadeUpUi("three")
    val head =
        listOf("/$FINGERPRINT_FILE", "/$LIST_FILE", "/$ROOT_PAGE", "/$FINGERPRINT_FILE")

    fun started(does: suspend TestScope.(StartedApp) -> Unit) =
        runTest { does(StartedApp(this, temporary.root)) }

    fun TestScope.start() = StartedApp(this, temporary.root)

    fun versions(): Set<String> =
        temporary.root
            .listFiles()
            .orEmpty()
            .single()
            .list()
            .orEmpty()
            .toSet()

    /** What the page hears of newer versions from now on. */
    fun TestScope.hears(page: OpenPage): List<String> {
        val heard = mutableListOf<String>()
        backgroundScope.launch { page.newer.collect { if (it != null) heard += it } }
        runCurrent()
        return heard
    }

    /** As long as nothing holds the host up, all that it can do is done by then. */
    fun TestScope.passes() {
        advanceTimeBy(1.hours)
        runCurrent()
    }
}
