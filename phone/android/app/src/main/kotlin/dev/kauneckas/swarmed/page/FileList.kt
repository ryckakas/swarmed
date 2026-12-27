package dev.kauneckas.swarmed.page

/**
 * The files of one version of a UI but for its root page, each with the SHA-256 of what is in it: a
 * line for each, `<64 hexadecimal digits> <name>`.
 *
 * **It is a host's word, so all of it is good or none of it is.** A list with one line that cannot
 * be right says nothing of the others.
 */
internal class FileList private constructor(
    private val hashes: Map<String, String>,
) {
    val names: Set<String> get() = hashes.keys

    /** What [name] has to hash to, or null if there is no such file. */
    operator fun get(name: String): String? = hashes[name]

    /** The list as the host sent it. */
    fun written(): String = hashes.entries.joinToString("") { (name, hash) -> "$hash $name\n" }

    override fun equals(other: Any?): Boolean = other is FileList && hashes == other.hashes

    override fun hashCode(): Int = hashes.hashCode()

    override fun toString(): String = "FileList"

    companion object {
        /**
         * How many files a UI may have. The one of the end of 2026 has 34 beside its root page. This
         * is 30 times as many, and still few enough for a phone to look through as the app starts.
         */
        const val MOST_FILES = 1_000

        /** How long a name may be. The longest at the end of 2026 has 70 letters. */
        const val LONGEST_NAME = 200

        /** What a list may be long. Anything longer is not even looked at. */
        private const val LONGEST = MOST_FILES * (SHA256_DIGITS + 1 + LONGEST_NAME + 1)

        /** The list that [bytes] are, or null if they are none that can be used. */
        fun read(bytes: ByteArray): FileList? {
            if (bytes.size > LONGEST) return null
            val lines = String(bytes, Charsets.UTF_8).split('\n')
            // Each line ends with a line feed, so that a list that was cut short is seen as such.
            val files = lines.dropLast(1).map(::file)
            val whole = lines.last().isEmpty() && files.size <= MOST_FILES && null !in files
            val hashes = files.filterNotNull().toMap()
            return if (whole && hashes.size == files.size) FileList(hashes) else null
        }

        /** The name and the hash that [line] gives, or null if it is broken. */
        private fun file(line: String): Pair<String, String>? {
            val hash = line.take(SHA256_DIGITS)
            val name = line.drop(SHA256_DIGITS + 1)
            val good = hash.isSha256() && line.getOrNull(SHA256_DIGITS) == ' ' && name.isOfAFile()
            return if (good) name to hash else null
        }

        /** Whether a host's UI can have a file by this name that the list names. */
        private fun String.isOfAFile(): Boolean =
            length <= LONGEST_NAME && this !in NOT_LISTED && split('/').all { it.isOfAPath() }

        /** The same rule as the host's own, `asset_path` in `crates/serve/src/files.rs`. */
        private fun String.isOfAPath(): Boolean =
            isNotEmpty() && this != "." && this != ".." && all { it in PATH_SIGNS }

        private val PATH_SIGNS =
            (
                ('a'..'z') + ('A'..'Z') + ('0'..'9') +
                    listOf(
                        '.',
                        '_',
                        '-',
                    )
            ).toSet()
    }
}

/** The root page. The list leaves it out, since the desktop app changes it after the build. */
internal const val ROOT_PAGE = "index.html"

/** The file that holds the version's [Fingerprint]. */
internal const val FINGERPRINT_FILE = "fingerprint.txt"

/** The file that holds the [FileList]. */
internal const val LIST_FILE = "files.txt"

private val NOT_LISTED = setOf(ROOT_PAGE, FINGERPRINT_FILE, LIST_FILE)
