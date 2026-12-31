package dev.kauneckas.swarmed.page

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome

/** The page of these tests, from their own assets, as a host with that UI hands it out. */
object TestPage : AsksHost {
    private val assets = InstrumentationRegistry.getInstrumentation().context.assets

    /** What is in each file, by its name. */
    val files: Map<String, ByteArray> =
        assets.list(FOLDER).orEmpty().associateWith { name ->
            assets.open("$FOLDER/$name").use { it.readBytes() }
        }

    private val list =
        (files.keys - ROOT_PAGE)
            .sorted()
            .joinToString("") { "${sha256(files.getValue(it))} $it\n" }
            .toByteArray()

    private val fingerprint = sha256(list + files.getValue(ROOT_PAGE))

    /** How the link to that host stands. */
    val up = Standing.Up(Welcome("0.4.41", listOf(1u), fingerprint), Way.Relay)

    /** Word for word the policy that a host sends with each file: `ui_policy` in `crates/serve`. */
    val policy =
        mapOf(
            POLICY_HEADER to
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; " +
                "connect-src 'self'; frame-src https://views.swarmed.invalid; " +
                "frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        )

    override suspend fun file(
        path: String,
        atMost: Long,
    ): Asked.Answered {
        val name = path.removePrefix("/")
        val body =
            when (name) {
                FINGERPRINT_FILE -> fingerprint.toByteArray()
                LIST_FILE -> list
                else -> files[name]
            }
        val headers = mapOf("Content-Type" to typeOf(name))
        return Asked.Answered(Answer(if (body == null) 404 else 200, headers, body ?: ByteArray(0)))
    }

    /** The same page from a host that sends [headers] with each file as well. */
    fun with(headers: Map<String, String>): AsksHost =
        AsksHost { path, atMost ->
            val sent = file(path, atMost).answer
            Asked.Answered(Answer(sent.status, sent.headers + headers, sent.body))
        }

    fun typeOf(name: String): String =
        when (name.substringAfterLast('.')) {
            "html" -> "text/html"
            "js" -> "text/javascript"
            else -> "text/plain"
        }

    private const val FOLDER = "page"
}
