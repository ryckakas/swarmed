package dev.kauneckas.swarmed.notices

import android.app.Application
import dev.kauneckas.swarmed.LoadsWhenTold
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.lock.StartsAgain
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.Description
import org.junit.runner.RunWith
import org.junit.runners.model.Statement
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The app asks another library in the tests, and what the true one does by itself ends in [LibraryAlone],
 * without which it knows of nothing that it could end or ask for.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
internal class NoTestReachesGoogleTest {
    private val phone = LibraryAlone()

    @Test
    fun `each app that the tests start has another push library in its place`() {
        for (app in listOf<SwarmedApp>(ScriptedApp(), StartsAgain(), LoadsWhenTold())) {
            assertTrue(app.javaClass.simpleName, app.pushes is ScriptedPushes)
        }
    }

    @Test
    fun `the part of the true library that asks Google is not there where that library is used`() {
        assertTrue("the manifest has it", phone.asksGoogle().isNotEmpty())
        val test =
            object : Statement() {
                override fun evaluate() = assertEquals(emptyList<Any>(), phone.asksGoogle())
            }
        phone.apply(test, Description.EMPTY).evaluate()
    }
}
