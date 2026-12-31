package dev.kauneckas.swarmed.rust.library

import org.junit.Assert.assertEquals

/** Checks what [told] makes of each case, and that there is no other case of [From]. */
internal inline fun <reified From : Any, To> everyCaseOf(
    vararg cases: Pair<From, To>,
    told: (From) -> To,
) {
    for ((from, to) in cases) assertEquals(to, told(from))
    val all = From::class.java.declaredClasses.filter { it.superclass == From::class.java }
    assertEquals(all.toSet(), cases.map { (from, _) -> from::class.java }.toSet())
}
