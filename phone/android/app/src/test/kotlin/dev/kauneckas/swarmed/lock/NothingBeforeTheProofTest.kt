package dev.kauneckas.swarmed.lock

import android.os.Looper
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.StartsApp
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.page.ScriptedPage
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowBiometricPrompt
import kotlin.time.Duration.Companion.minutes
import kotlin.time.toJavaDuration

/**
 * What the lock is there for: before whoever holds the phone has shown who they are, the app loads
 * nothing, calls nobody and says nothing of a host. All of it but the edges is the app itself, which
 * finds a host and its page on the phone, from an earlier start.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = StartsAgain::class)
class NothingBeforeTheProofTest : StartsApp() {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val app = ApplicationProvider.getApplicationContext<StartsAgain>()

    /** What the app has done since its start, and what it says of its host now. */
    private data class Did(
        val webViews: Int = 0,
        val openPhones: Int = 0,
        val linksAtRest: List<Boolean> = listOf(true),
        /** How often a link was told to try, or to rest. */
        val linksTold: List<String> = emptyList(),
        val networksWatched: Int = 0,
        val saysOfTheHost: List<String> = emptyList(),
    )

    private fun did(): Did {
        compose.waitForIdle()
        return Did(
            webViews = app.web.opened.size,
            openPhones = app.madeUp.phones.count { it.isOpen },
            linksAtRest = app.madeUp.links.map { it.beganAtRest },
            linksTold = app.madeUp.links.flatMap { it.looks },
            networksWatched = app.networksWatched,
            saysOfTheHost = said().filter { NAME in it },
        )
    }

    /** All that is written or read out in any window of the app. */
    private fun said(): List<String> =
        compose
            .onAllNodes(SemanticsMatcher("anything") { true }, useUnmergedTree = true)
            .fetchSemanticsNodes()
            .flatMap { it.config.words() }

    private fun SemanticsConfiguration.words(): List<String> =
        listOfNotNull(
            getOrNull(SemanticsProperties.PaneTitle),
            getOrNull(SemanticsProperties.StateDescription),
        ) +
            getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }

    /** The app pairs with a host and shows its page, and is ended. */
    private fun ranBefore() =
        runTest {
            val before = start(Phone(app.noBackupFilesDir, app.web.profiles))
            before.pairs(name = NAME)
            before.comes()
            before.view.draws()
            before.view.says(look("dark"))
            runCurrent()
        }

    private fun opens(): ActivityScenario<MainActivity> {
        ranBefore()
        app.starts()
        return ActivityScenario.launch(MainActivity::class.java).also { compose.waitForIdle() }
    }

    private fun ActivityScenario<MainActivity>.isAwayFor(minutes: Int) {
        moveToState(Lifecycle.State.CREATED)
        shadowOf(Looper.getMainLooper()).idleFor(minutes.minutes.toJavaDuration())
        moveToState(Lifecycle.State.RESUMED)
        compose.waitForIdle()
    }

    @Test
    fun `a start does nothing before the proof, and then all of it once`() {
        opens().use {
            assertEquals(Did(), did())
            provesInTheDialog()
            assertEquals(once, did().copy(saysOfTheHost = emptyList()))
        }
    }

    @Test
    fun `without a screen lock there is nobody to ask, and it does all of it at once`() {
        app.locked.hasScreenLock = false
        opens().use {
            assertEquals(once, did().copy(saysOfTheHost = emptyList()))
            assertNull(ShadowBiometricPrompt.getCurrentPrompt())
        }
    }

    /** The user said so on the other computer, and has the phone locked meanwhile. */
    @Test
    fun `a host that says yes while the app is locked has its link wait for the proof`() {
        app.locked.key = KeySays.Usable
        opens().use { scenario ->
            val ready = runBlocking { app.hosts.ready(mac) }
            val attempt = (ready as Ready.Go).attempt
            runBlocking { attempt.numberCame("Mac") }
            app.locked.key = KeySays.NotProven
            scenario.isAwayFor(minutes = 6)
            runBlocking { assertTrue(attempt.paired() is Saved.Yes) }
            // The link before it is over, and with it the page of its host.
            val now = did().copy(webViews = 0, networksWatched = 0)
            assertEquals(Did(), now)
            assertEquals("the page of the new one is not loaded", 1, app.web.opened.size)
            provesInTheDialog()
            val after = did()
            assertEquals(listOf("try"), after.linksTold)
            assertEquals(1, after.openPhones)
        }
    }

    @Test
    fun `back after more than five minutes the page and the link wait for the proof`() {
        app.locked.key = KeySays.Usable
        opens().use { scenario ->
            val page = app.web.opened.single()
            compose.runOnUiThread {
                page.draws()
                page.says(ScriptedPage.DRAFTS)
                page.says(ScriptedPage.draft("1/message/12", "Please water the roses"))
            }
            val before = did().copy(saysOfTheHost = emptyList())
            app.locked.key = KeySays.NotProven
            scenario.isAwayFor(minutes = 6)
            val rests = before.copy(linksTold = before.linksTold + "rest")
            assertEquals(rests, did())
            provesInTheDialog()
            val told = rests.linksTold + "try"
            val after = did()
            assertEquals(told, after.linksTold)
            assertEquals(before.networksWatched + 1, after.networksWatched)
            assertSame(page, app.web.opened.single())
            assertFalse(page.isClosed)
        }
    }

    /** What there is of all of it once the app is open. */
    private val once =
        Did(webViews = 1, openPhones = 1, linksTold = listOf("try"), networksWatched = 1)

    private companion object {
        const val NAME = "Studio"
    }
}
