package dev.kauneckas.swarmed.rust.library

import com.sun.jna.Callback
import com.sun.jna.Pointer
import com.sun.jna.Structure
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.loadRust
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.lang.reflect.Method
import java.lang.reflect.Modifier
import java.util.concurrent.TimeUnit

/**
 * That every struct which can cross by value has been used once when the library is loaded, so that
 * no two first uses can meet: `lookup.rs` in crates/phone-ffi says what came of that.
 *
 * It finds the structs by itself, so an async method of another kind that Kotlin is to implement
 * fails it until `UniffiLibrary` has a first answer for that kind too.
 *
 * With a JNA that has the fix, this passes without any first answer: `Engine::first_answer` says
 * which one that is.
 */
class FirstUseTest {
    @get:Rule
    val folder = TemporaryFolder()

    @Test
    fun `every struct that crosses by value is described in full once the library is loaded`() {
        val sizes = sizesInAFreshProcess()
        val known = setOf("RustBuffer\$ByValue", "$ANSWER\$UniffiByValue")
        assertTrue("found only ${sizes.keys}", sizes.keys.containsAll(known))
        val unused = sizes.filterValues { (described, whole) -> described != whole }
        assertEquals("described with another size than they have", emptyMap<String, Any>(), unused)
    }

    /** Another test here may have looked a name up before, which would hide what this one is for. */
    private fun sizesInAFreshProcess(): Map<String, Pair<Long, Long>> {
        val java = File(System.getProperty("java.home"), "bin/java").path
        val same = listOf("java.class.path", "jna.library.path")
        val properties = same.map { "-D$it=${System.getProperty(it)}" }
        val main = "${FirstUseTest::class.java.name}Kt"
        // Into a file, since whoever reads from the process itself waits for as long as it runs.
        val output = folder.newFile()
        val process = ProcessBuilder(listOf(java) + properties + main).redirectErrorStream(true)
        val fresh = process.redirectOutput(output).start()
        val ended = fresh.waitFor(LIMIT_IN_SECONDS, TimeUnit.SECONDS)
        if (!ended) fresh.destroyForcibly().waitFor()
        val printed = output.readText()
        assertTrue("ran for over $LIMIT_IN_SECONDS seconds, and printed: $printed", ended)
        assertEquals(printed, 0, fresh.exitValue())
        return SIZES.findAll(printed).associate { size ->
            val (name, described, whole) = size.destructured
            name to (described.toLong() to whole.toLong())
        }
    }

    private companion object {
        /** What the answer to a lookup crosses in. */
        const val ANSWER = "UniffiForeignFutureResultRustBuffer"

        /** It takes less than one. */
        const val LIMIT_IN_SECONDS = 60L

        val SIZES = Regex("""^(\S+) is described with (\d+) of (\d+)$""", RegexOption.MULTILINE)
    }
}

private const val GENERATED = "dev.kauneckas.swarmed.rust.generated"

/** What runs in the fresh process: it loads the library as the app does, and looks nothing up. */
fun main() {
    check(loadRust(TestContext) is Loaded.Ready)
    val structs = reached().filter { it.byValue }.map { it.type.asSubclass(Structure::class.java) }
    for (struct in structs.distinct().map { Structure.newInstance(it) }) {
        val name = struct.javaClass.name.substringAfterLast('.')
        println("$name is described with ${described(struct)} of ${struct.size()}")
    }
}

/**
 * The size in the description by which JNA has this struct copied, 0 if nothing has used it.
 *
 * By the method with which JNA itself asks for it, and not from the table behind that: there is
 * nothing in there before somebody asks, whether or not JNA has the fix.
 */
private fun described(struct: Structure): Long {
    val asks = Structure::class.java.getDeclaredMethod("getTypeInfo")
    asks.isAccessible = true
    return (asks.invoke(struct) as Pointer).getLong(0)
}

/** A type that crosses, and whether it does so by value: itself, or in a struct that does. */
private data class Crosses(
    val type: Class<*>,
    val byValue: Boolean,
)

/**
 * All that the generated code can pass to Rust or get from it: from the functions of the library on
 * to the fields of each struct, and to what each callback takes and gives. What UniFFI declares and
 * nothing can pass is not among it.
 */
private fun reached(): Set<Crosses> {
    val libraries = listOf("UniffiLib", "IntegrityCheckingUniffiLib")
    val methods = libraries.flatMap { Class.forName("$GENERATED.$it").declaredMethods.toList() }
    val reached = linkedSetOf<Crosses>()
    var next = methods.filter { Modifier.isNative(it.modifiers) }.flatMap(::passedBy)
    while (next.isNotEmpty()) next = next.filter(reached::add).flatMap(::leadsTo)
    return reached
}

private fun passedBy(method: Method): List<Crosses> =
    (method.parameterTypes + method.returnType).map { Crosses(it, it.isA<Structure.ByValue>()) }

private fun leadsTo(from: Crosses): List<Crosses> =
    when {
        from.type.isA<Structure>() -> {
            from.type.fields.filterNot { Modifier.isStatic(it.modifiers) }.map {
                val inPlace = it.type.isA<Structure>() && !it.type.isA<Structure.ByReference>()
                Crosses(it.type, from.byValue && inPlace)
            }
        }

        from.type.isA<Callback>() -> {
            from.type.methods
                .filter { it.name == Callback.METHOD_NAME }
                .flatMap(::passedBy)
        }

        else -> {
            emptyList()
        }
    }

private inline fun <reified T> Class<*>.isA() = T::class.java.isAssignableFrom(this)
