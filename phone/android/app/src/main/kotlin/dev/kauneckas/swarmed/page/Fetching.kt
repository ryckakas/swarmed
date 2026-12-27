package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Broke
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/** Asks a host for one of the files of its UI, by a path that begins with a slash. */
fun interface AsksHost {
    suspend fun file(path: String): Asked
}

/**
 * One try to fetch all that is not here yet of [version], which the host says it has.
 *
 * **The host may be updated between any two answers.** So each file has to hash to what the list
 * says. The list and the root page, which no hash holds, are taken only if the host names the same
 * version before and after them. It has to name it once more after the last file. What that cannot
 * notice is a host that has another version just as it answers for the root page, and this one again
 * right after.
 *
 * What was fetched and checked stays for the next try. The list and the root page are asked for anew
 * by each.
 */
internal class Fetching(
    private val version: UiVersion,
    private val host: AsksHost,
    /** Called once pages can have the version, though files may still be missing. */
    private val settled: () -> Unit,
) {
    private lateinit var list: FileList
    private lateinit var root: Answer
    private val bytes = AtomicLong()
    private val ended = AtomicReference<Came?>()

    /** Each step gives null to go on, or what the try ends with. */
    suspend fun run(): Came =
        saysTheSame()
            ?: readList()
            ?: readRoot()
            ?: saysTheSame()
            ?: settle()
            ?: files()
            ?: saysTheSame()
            ?: Came.All

    private suspend fun saysTheSame(): Came? =
        get(FINGERPRINT_FILE) { answer ->
            Came.Unsettled.takeIf { Fingerprint.read(String(answer.body)) != version.fingerprint }
        }

    /** The desktop app answers with its root page for a file it does not have, which is no list. */
    private suspend fun readList(): Came? {
        val came =
            get(LIST_FILE) { answer ->
                val read = FileList.read(answer.body)
                if (read != null) list = read
                Came.Unsettled.takeIf { read == null }
            }
        // Only of a host that was not just updated does that say anything.
        return if (came == Came.Unsettled) saysTheSame() ?: Came.NoPage else came
    }

    private suspend fun readRoot(): Came? =
        get(ROOT_PAGE) {
            root = it
            null
        }

    private fun settle(): Came? =
        when {
            !version.takes(list) -> {
                Came.Unsettled
            }

            !version.folder.keep(ROOT_PAGE, root) -> {
                Came.NotKept
            }

            else -> {
                version.settle(list)
                settled()
                Came.NoPage.takeIf { bytes.addAndGet(version.size()) > MOST_BYTES }
            }
        }

    private suspend fun files(): Came? {
        coroutineScope { repeat(AT_ONCE) { launch { fetchEach() } } }
        return ended.get()
    }

    /** What is under way when another fails is still finished, since the next try can use it. */
    private suspend fun fetchEach() {
        while (ended.get() == null) {
            val name = version.next() ?: return
            val came = get(name) { keep(name, it) }
            if (came != null) ended.compareAndSet(null, came)
        }
    }

    private fun keep(
        name: String,
        answer: Answer,
    ): Came? =
        when {
            sha256(answer.body) != list[name] -> {
                Came.Unsettled
            }

            bytes.addAndGet(answer.body.size.toLong()) > MOST_BYTES -> {
                Came.NoPage
            }

            !version.folder.keep(name, answer) -> {
                Came.NotKept
            }

            else -> {
                version.arrived(name)
                null
            }
        }

    /** Asks for the file [name], and has [use] look at it if the host gave it. */
    private suspend fun get(
        name: String,
        use: (Answer) -> Came?,
    ): Came? =
        when (val asked = host.file("/$name")) {
            is Asked.Answered -> {
                refused(asked.answer) ?: use(asked.answer)
            }

            is AskFailed.NotSent,
            is AskFailed.NoAnswer,
            is AskFailed.NotDone,
            is AskFailed.AnswerGone,
            is AskFailed.NotPaired,
            -> {
                Came.Lost
            }

            is AskFailed.TooLarge -> {
                Came.NoPage
            }

            is AskFailed.NotUnderstood, is AskFailed.Refused, is Broke -> {
                Came.Unsettled
            }
        }

    private fun refused(answer: Answer): Came? =
        when {
            answer.status >= SERVER_ERROR -> Came.Lost
            answer.status != OK || !answer.headers.all { it.canBeSent() } -> Came.Unsettled
            else -> null
        }

    /**
     * Whether a page can be given the header as it is. A file with one that is broken is refused
     * whole, since the page's policy could be the one that is lost otherwise.
     */
    private fun Map.Entry<String, String>.canBeSent(): Boolean =
        HEADER_NAME.matches(key) && value.all { it in ' '..'~' }

    companion object {
        /**
         * How many files are asked for at once. A host answers 16 requests of a phone at a time, and
         * the page has its own.
         */
        const val AT_ONCE = 4

        /**
         * How large all files of a version may be together. Those of the end of 2026 have 3.6 MB.
         * This is 14 times as much, and little enough for a phone to keep a few of them.
         */
        const val MOST_BYTES = 50L * 1024 * 1024

        private const val OK = 200
        private const val SERVER_ERROR = 500
        private val HEADER_NAME = Regex("[A-Za-z0-9-]+")
    }
}

/** What came of one try to fetch a version. */
internal enum class Came {
    /** All files are here, and the host still has this version. */
    All,

    /** The link was lost, or the host cannot answer now. */
    Lost,

    /** A file is not what the list says, or the host has another version by now. */
    Unsettled,

    /** The host has no list, or one that cannot be used: no try will get a page out of it. */
    NoPage,

    /** The phone could not write a file. */
    NotKept,
}
