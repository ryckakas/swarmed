package dev.kauneckas.swarmed.page

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PiecesTest {
    private fun ByteArray.pieces(most: Int) =
        buildList { inPieces(most) { text, last -> add(text to last) } }

    private fun String.pieces(most: Int) =
        buildList { inPieces(most) { text, last -> add(text to last) } }

    private fun assertWhole(
        text: String,
        pieces: List<Pair<String, Boolean>>,
        most: Int,
    ) {
        assertEquals(text, pieces.joinToString("") { it.first })
        assertEquals(List(pieces.size) { it == pieces.lastIndex }, pieces.map { it.second })
        for ((piece, _) in pieces) {
            assertTrue(piece.length <= most)
            assertTrue(piece.isEmpty() || !piece.first().isLowSurrogate())
            assertTrue(piece.isEmpty() || !piece.last().isHighSurrogate())
        }
    }

    @Test
    fun `no piece ends inside a letter, wherever the edges fall`() {
        for (letter in listOf("a", "é", "–", "🌹", "aé–🌹", "🌹🌹a")) {
            for (before in 0..8) {
                val text = "x".repeat(before) + letter.repeat(20)
                for (most in 4..12) {
                    assertWhole(text, text.toByteArray().pieces(most), most)
                    assertWhole(text, text.pieces(most), most)
                }
            }
        }
    }

    @Test
    fun `there is always one piece, and none too many`() {
        assertEquals(listOf("" to true), ByteArray(0).pieces(4))
        assertEquals(listOf("" to true), "".pieces(4))
        assertEquals(listOf("abcd" to true), "abcd".toByteArray().pieces(4))
        assertEquals(listOf("abcd" to false, "e" to true), "abcde".pieces(4))
    }

    @Test
    fun `an answer of several megabytes comes whole`() {
        val text = "é–🌹a".repeat(500_000)
        assertWhole(text, text.toByteArray().pieces(PIECE), PIECE)
        assertWhole(text, text.pieces(PIECE), PIECE)
    }

    @Test
    fun `bytes that are no text come to an end too`() {
        for (byte in listOf(0x80, 0xff, 0xf0, 0xc3)) {
            val pieces = ByteArray(1_000) { byte.toByte() }.pieces(7)
            assertTrue(pieces.last().second)
            assertTrue(pieces.all { (text, _) -> text.length <= 7 })
        }
        val halves = "\ud83c".repeat(100) + "\udf39".repeat(100)
        assertEquals(halves, halves.pieces(4).joinToString("") { it.first })
    }
}
