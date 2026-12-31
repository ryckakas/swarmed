package dev.kauneckas.swarmed.rust.library

import dev.kauneckas.swarmed.rust.Pushed
import dev.kauneckas.swarmed.rust.Waiting
import dev.kauneckas.swarmed.rust.generated.readPush
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/**
 * That each push is read as it is recorded for both sides, by the library as it was built for this
 * computer. One that is added there fails here until somebody has written down what it says.
 */
class RecordedPushesTest {
    private val pushes: Map<String, String> =
        generateSequence(File("").absoluteFile, File::getParentFile)
            .map { File(it, "crates/protocol/recorded/1/push") }
            .first(File::isDirectory)
            .listFiles { file -> file.name.startsWith(PUSH) }
            .orEmpty()
            .associate { it.name.removePrefix(PUSH).removeSuffix(".json") to it.readText() }

    @Test
    fun `every push is read as it is meant`() = assertEquals(SAID, pushes.mapValues(::said))

    /** As a later host may write them, which this app has to get on with. */
    @Test
    fun `every push is read the same with fields that nobody knows at every level`() {
        val later = pushes.mapValues { (_, text) -> text.replace("{", """{"later":{"a":[1]},""") }
        assertEquals(SAID, later.mapValues(::said))
    }

    private fun said(push: Map.Entry<String, String>): String =
        when (val read = readPush(push.value.toByteArray()).told()) {
            is Pushed.Waits -> {
                val waits = read.waits.map { "\n${it.said()}" }.joinToString("")
                "${read.number} and ${read.more} more$waits"
            }

            is Pushed.Sample,
            is Pushed.NotPaired,
            is Pushed.SomethingWaits,
            is Pushed.Unknown,
            -> {
                read.toString()
            }
        }

    private fun Waiting.said(): String {
        val names = "$title / $repository / $task"
        val sound = if (quiet) "quiet" else "loud"
        return "${wait.session} ${wait.kind} ${wait.since} $sound: $names"
    }

    private companion object {
        const val PUSH = "host-push-"
        const val ROSES =
            "\n12 NeedsYou 1798279200 loud: Water the roses / garden / water-the-roses"
        const val HEDGE = "Plant a hedge behind the shed / garden / hedge"

        val SAID =
            mapOf(
                "chat" to
                    "1798279208000 and 0 more" +
                    "\n21 Finished 1798279140 loud: Which roses need the least water? / null / roses",
                "failed" to "1798279206000 and 0 more\n15 Failed 1798278600 loud: $HEDGE",
                "finished" to
                    "1798279207000 and 0 more" +
                    "\n9 Finished 1798275600 loud: Paint the fence / garden / fence",
                "needs-you" to "1798279205000 and 0 more$ROSES",
                "not-paired" to "NotPaired",
                "nothing-waits" to "1798279215000 and 0 more",
                "quiet" to
                    "1798279209000 and 0 more$ROSES\n15 Failed 1798278600 quiet: $HEDGE",
                "sample" to "Sample",
                "too-long" to
                    "1798279210000 and 3 more$ROSES\n15 Failed 1798278600 loud: $HEDGE",
            )
    }
}
