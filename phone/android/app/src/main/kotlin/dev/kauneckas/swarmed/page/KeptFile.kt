package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import org.json.JSONObject
import java.io.DataInputStream
import java.io.File
import java.io.FileInputStream
import java.io.IOException

/**
 * One file of a UI on the phone's disk: how the host answered, and then what is in the file. The two
 * are in one file, so that they are always of one answer.
 */
internal class KeptFile private constructor(
    /** The SHA-256 of what is in it. */
    val hash: String,
    /** How many bytes are in it. */
    val length: Long,
    private val status: Int,
    private val headers: Map<String, String>,
) {
    private fun written(): ByteArray =
        JSONObject()
            .put(HASH, hash)
            .put(LENGTH, length)
            .put(STATUS, status)
            .put(HEADERS, JSONObject(headers))
            .toString()
            .toByteArray()

    companion object {
        /** Puts [answer] at [file]. False if it is not on the disk now. */
        fun write(
            file: File,
            answer: Answer,
        ): Boolean =
            putInPlace(file) {
                val length = answer.body.size.toLong()
                val head = KeptFile(sha256(answer.body), length, answer.status, answer.headers)
                val written = head.written()
                it.writeInt(written.size)
                it.write(written)
                it.write(answer.body)
            }

        /** What is at [file], or null if it is not there or cannot be read. */
        fun look(file: File): KeptFile? = opened(file) { kept, body -> kept.also { body.close() } }

        /** The file at [file] for a page, or null if it is not there or cannot be read. */
        fun open(file: File): PageFile? =
            opened(file) { kept, body -> PageFile(kept.status, kept.headers, body) }

        /** Gives [use] the stream of what is in the file, which [use] has to close. */
        private fun <T : Any> opened(
            file: File,
            use: (KeptFile, FileInputStream) -> T,
        ): T? = if (file.isFile) readOrNull { closedUnless(FileInputStream(file), use) } else null

        private fun <T : Any> closedUnless(
            stream: FileInputStream,
            use: (KeptFile, FileInputStream) -> T,
        ): T {
            var given: T? = null
            try {
                return use(read(stream), stream).also { given = it }
            } finally {
                if (given == null) stream.close()
            }
        }

        /** Reads up to what is in the file, all of which has to be there. */
        private fun read(stream: FileInputStream): KeptFile {
            val from = DataInputStream(stream)
            val size = from.readInt()
            if (size !in 1..stream.channel.size()) throw IOException("no head")
            val fields = JSONObject(String(ByteArray(size).also(from::readFully)))
            val sent = fields.getJSONObject(HEADERS)
            val kept =
                KeptFile(
                    hash = fields.getString(HASH),
                    length = fields.getLong(LENGTH),
                    status = fields.getInt(STATUS),
                    headers = sent.keys().asSequence().associateWith(sent::getString),
                )
            val left = stream.channel.size() - stream.channel.position()
            if (left != kept.length) throw IOException("not as long as it was")
            return kept
        }

        private const val HASH = "sha256"
        private const val LENGTH = "length"
        private const val STATUS = "status"
        private const val HEADERS = "headers"
    }
}
