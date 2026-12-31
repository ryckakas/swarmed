package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.NoLink
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.runBlocking
import java.io.ByteArrayInputStream
import java.io.InputStream

/**
 * What one load of a page has in its frames: agents' views, MCP apps, and the check by which the page
 * finds out whether WebView keeps those off the network.
 *
 * - **Each is asked of the page's own host,** over the link that there is now. That gives a phone only
 *   what it has handed out to this phone.
 * - **WebView's own thread waits here for it,** and each that waits holds one: also those in line,
 *   since two are under way at a time and the others come in the order in which they were asked for
 *   ([Room.view]). A few hold up none of the page's files, and many do for a moment, until WebView has
 *   made more threads. How long one waits in line has no limit: it comes by itself once the link is
 *   back.
 * - **It ends at once as nobody wants it any more:** as the page is gone, loads itself again, or
 *   belongs to a host that is not shown and has no link ([NoLink]).
 * - **Nothing of it stays.** It is on no disk and in no log, and in the app's memory only until WebView
 *   has read it.
 */
class Views internal constructor(
    private val host: StateFlow<Shown.OnHost>,
    private val room: Room,
) : AutoCloseable {
    private val closed = MutableStateFlow(false)

    /** Whether a view or an app came. The check is neither: every page asks for it first. */
    @Volatile
    var isUsed = false
        private set
    private val lent = mutableSetOf<Document>()
    private val isOver =
        combine(host, closed) { shown, closed -> closed || shown.asks === NoLink }.filter { it }

    /**
     * The document at [path], which begins with a slash, or null if it does not come. It blocks until
     * either is known. Whoever gets one closes it.
     */
    internal fun document(path: String): Document? {
        val place = room.Place()
        val nothing = isOver.map<_, Answer?> { null }
        val answer = runBlocking { merge(nothing, flow { emit(asked(path, place)) }).first() }
        val document = answer?.takeIf(Answer::isWhole)?.let { lend(it, place) }
        // Whatever still comes of it finds no place any more.
        if (document == null) place.ends()
        return document
    }

    /** It only reads, so it can go out twice. The second one waits for the next link by itself. */
    private suspend fun asked(
        path: String,
        place: Room.Place,
    ): Answer? =
        room.view {
            val first = ask(path, place)
            val isLost = first is AskFailed.NotSent || first is AskFailed.NoAnswer
            val asked = if (isLost) ask(path, place) else first
            (asked as? Asked.Answered)?.answer
        }

    private suspend fun ask(
        path: String,
        place: Room.Place,
    ): Asked =
        place.ask { left ->
            // Its turn may have come only because the page is gone, and with it what was under way.
            val link = if (closed.value) NoLink else host.value.asks
            link.ask(Request.view(path).atMost(minOf(left, LARGEST)))
        }

    /** Null once this is closed. */
    private fun lend(
        answer: Answer,
        place: Room.Place,
    ): Document? {
        val document =
            Document(answer) {
                place.ends()
                synchronized(lent) { lent -= it }
            }
        val isLent = synchronized(lent) { !closed.value && lent.add(document) }
        if (isLent && !document.isCheck) isUsed = true
        return document.takeIf { isLent }
    }

    /** The page is gone, or loads itself again. What WebView has not read by now it does not get. */
    override fun close() {
        val all =
            synchronized(lent) {
                closed.value = true
                lent.toList()
            }
        all.forEach(Document::close)
    }

    internal companion object {
        /**
         * How many bytes one may have: as many as the page can hand its host in one call, which is how
         * it has a document put there for a frame.
         */
        const val LARGEST = Body.LARGEST.toLong()
    }
}

/** One document for a frame, as its host gave it. */
internal class Document(
    answer: Answer,
    /** Called as this is closed, from when on it takes no memory any more. */
    private val gone: (Document) -> Unit = {},
) : AutoCloseable {
    /** What the host has it do and leave, or null if it said nothing of that. */
    val policy: String? = answer.header(POLICY_HEADER)

    /**
     * Whether it is the check by which the page finds out what WebView heeds, and so nobody else's. It
     * alone may ask the address that all of these come from: a view asks nobody, and that is no address
     * which an app can declare.
     */
    val isCheck: Boolean = policy.orEmpty().split(';').any { it.trim() == ASKS_ITS_OWN }

    /** What it may connect to: of a view that is nothing. */
    val reaches: Set<Reach> = reachesOf(answer.header(LIST_HEADER))

    @Volatile
    private var left: InputStream? = ByteArrayInputStream(answer.body)

    /** For WebView, which closes it once it has read it, or once its frame is gone. */
    val body: InputStream =
        object : InputStream() {
            override fun read(): Int = left?.read() ?: END

            override fun read(
                into: ByteArray,
                from: Int,
                most: Int,
            ): Int = left?.read(into, from, most) ?: END

            override fun available(): Int = left?.available() ?: 0

            override fun close() = this@Document.close()
        }

    override fun close() {
        left = null
        gone(this)
    }

    private companion object {
        const val END = -1

        /** As `DocumentPolicy::of_check` in `crates/core` writes it. */
        const val ASKS_ITS_OWN = "connect-src $VIEWS_ADDRESS"
    }
}

private fun Answer.header(name: String): String? =
    headers.entries.find { it.key.equals(name, ignoreCase = true) }?.value
