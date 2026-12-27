package dev.kauneckas.swarmed.hosts

import android.content.res.Resources
import dev.kauneckas.swarmed.R
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import kotlin.math.cbrt
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sqrt

/** That the colours of hosts can be told apart, by whoever looks at them, and seen at all. */
@RunWith(RobolectricTestRunner::class)
class HostColoursTest {
    @Test
    @Config(qualifiers = "notnight")
    fun `can be told apart in light`() = assertApart()

    @Test
    @Config(qualifiers = "night")
    fun `can be told apart in dark`() = assertApart()

    @Test
    @Config(qualifiers = "notnight")
    fun `stand out from every background in light`() = assertStandOut()

    @Test
    @Config(qualifiers = "night")
    fun `stand out from every background in dark`() = assertStandOut()

    @Test
    @Config(qualifiers = "notnight")
    fun `do not look black in light`() {
        for (colour in HostColour.entries) {
            val (lightness) = oklab(light(colour.resource))
            assertTrue("$colour: $lightness", lightness >= 0.42)
        }
    }

    private fun assertApart() {
        val colours = HostColour.entries
        for ((sight, seen) in sights) {
            for (one in colours) {
                for (other in colours.drop(one.ordinal + 1)) {
                    val apart = distance(seen(light(one.resource)), seen(light(other.resource)))
                    assertTrue("$one and $other, $sight: $apart", apart >= 12)
                }
            }
        }
    }

    private fun assertStandOut() {
        for (colour in HostColour.entries) {
            for (background in listOf(R.color.dusk, R.color.panel, R.color.raised)) {
                val by = contrast(light(colour.resource), light(background))
                assertTrue("$colour: $by", by >= 3)
            }
        }
    }

    private fun light(resource: Int): List<Double> {
        val resources: Resources = RuntimeEnvironment.getApplication().resources
        val colour = resources.getColor(resource, null)
        return listOf(16, 8, 0).map { shift ->
            val part = (colour shr shift and 0xff) / 255.0
            if (part <= 0.04045) part / 12.92 else ((part + 0.055) / 1.055).pow(2.4)
        }
    }

    private fun contrast(
        one: List<Double>,
        other: List<Double>,
    ): Double {
        val lights = listOf(one, other).map { (r, g, b) -> 0.2126 * r + 0.7152 * g + 0.0722 * b }
        return (max(lights[0], lights[1]) + 0.05) / (min(lights[0], lights[1]) + 0.05)
    }

    /** In OKLab, times 100: made so that the same distance looks the same everywhere. */
    private fun distance(
        one: List<Double>,
        other: List<Double>,
    ): Double {
        val squares = oklab(one).zip(oklab(other)) { a, b -> (a - b).pow(2) }
        return 100 * sqrt(squares.sum())
    }

    private fun oklab(light: List<Double>): List<Double> =
        light.through(toCones).map { cbrt(it) }.through(toLab)

    private fun List<Double>.through(rows: List<List<Double>>): List<Double> =
        rows.map { row -> row.zip(this) { a, b -> a * b }.sum() }

    private companion object {
        /** By Machado, Oliveira and Fernandes, 2009, for sight without one kind of cone. */
        val withoutRed =
            listOf(
                listOf(0.152286, 1.052583, -0.204868),
                listOf(0.114503, 0.786281, 0.099216),
                listOf(-0.003882, -0.048116, 1.051998),
            )
        val withoutGreen =
            listOf(
                listOf(0.367322, 0.860646, -0.227968),
                listOf(0.280085, 0.672501, 0.047413),
                listOf(-0.011820, 0.042940, 0.968881),
            )

        /** By Ottosson, 2020: https://bottosson.github.io/posts/oklab/ */
        val toCones =
            listOf(
                listOf(0.4122214708, 0.5363325363, 0.0514459929),
                listOf(0.2119034982, 0.6806995451, 0.1073969566),
                listOf(0.0883024619, 0.2817188376, 0.6299787005),
            )
        val toLab =
            listOf(
                listOf(0.2104542553, 0.7936177850, -0.0040720468),
                listOf(1.9779984951, -2.4285922050, 0.4505937099),
                listOf(0.0259040371, 0.7827717662, -0.8086757660),
            )
    }

    private val sights: Map<String, (List<Double>) -> List<Double>> =
        mapOf(
            "as most see them" to { it },
            "without red" to { it.asSeen(withoutRed) },
            "without green" to { it.asSeen(withoutGreen) },
        )

    private fun List<Double>.asSeen(by: List<List<Double>>): List<Double> =
        through(by).map { it.coerceIn(0.0, 1.0) }
}
