package dev.kauneckas.swarmed.rust.library

import android.content.ContextWrapper
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.loadRust
import org.junit.Assert.assertTrue
import org.junit.Test

/** Calls the library as it was built for this computer. */
class UniffiLibraryTest {
    @Test
    fun `is found by its name and says its version`() {
        val loaded = loadRust(TestContext) as Loaded.Ready
        val version = loaded.rust.version
        assertTrue(version, version.matches(Regex("""\d+\.\d+\.\d+""")))
    }
}

/** Android's own answers to nothing here: only where classes are found is asked of it. */
private object TestContext : ContextWrapper(null) {
    override fun getClassLoader(): ClassLoader = TestContext::class.java.classLoader!!
}
