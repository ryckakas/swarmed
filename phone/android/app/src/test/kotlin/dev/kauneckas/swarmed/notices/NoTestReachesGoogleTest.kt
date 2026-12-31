package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.LoadsWhenTold
import dev.kauneckas.swarmed.ScriptedApp
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.lock.StartsAgain
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Whatever a test does with an app of these, the push library itself is not asked. */
@RunWith(RobolectricTestRunner::class)
class NoTestReachesGoogleTest {
    @Test
    fun `each app that the tests start has another push library in its place`() {
        for (app in listOf<SwarmedApp>(ScriptedApp(), StartsAgain(), LoadsWhenTold())) {
            assertTrue(app.javaClass.simpleName, app.pushes is ScriptedPushes)
        }
    }
}
