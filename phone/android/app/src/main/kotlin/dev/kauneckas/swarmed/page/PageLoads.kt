package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.share.Drawn
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The host's page in one WebView, each time that it is loaded: first by the app, and again whenever
 * the page loads itself.
 *
 * - **Each load is another page,** with an [OpenPage] and a [PageCalls] of its own. It begins as
 *   WebView asks for the root page, whatever made it ask: how a page came to load itself again is
 *   told in another way by each WebView.
 * - **A message belongs to the load whose way back it came with.** WebView makes another for each
 *   document, and the app has it only once the page has said something.
 * - **What the page before had stays until the new one speaks,** since it is on the screen and may
 *   still say something, such as a press. Its files stay longer than that, so that none goes which
 *   the new one needs.
 * - **Once a load has begun, every file is of that one,** also for the page before while it is still
 *   there: no request says which document asks, and a page that stops its own load harms only itself.
 *   So it is with what its frames show ([Views]).
 */
class PageLoads(
    /** Gives what a page is loaded from, or null if there is nothing. */
    private val opens: () -> OpenPage?,
    /** Gives what a page has in its frames, anew for each load. */
    private val views: () -> Views,
    /** Gives what stands behind a page, by what it was loaded from and a way to say something to it. */
    private val calls: (OpenPage, (String) -> Unit) -> PageCalls,
) : AutoCloseable {
    private val count = MutableStateFlow(0)
    private val files = MutableStateFlow<OpenPage?>(null)
    private val none = MutableStateFlow(false)
    private val behind = MutableStateFlow<PageCalls?>(null)

    @Volatile
    private var frames: Views? = null

    /** Whether any load has had one in one of its frames. */
    @Volatile
    private var hadDocuments = false
    private var spoke: Spoke? = null
    private var closed = false

    /** How often the page was loaded so far. */
    val begun: StateFlow<Int> = count.asStateFlow()

    /** What the page was last loaded from, or null before the first time. */
    val page: StateFlow<OpenPage?> = files.asStateFlow()

    /** Whether the page was to be loaded and there was nothing to load it from. It shows nothing. */
    val missed: StateFlow<Boolean> = none.asStateFlow()

    /** Whether the page that was loaded last has had a view or an app in one of its frames. */
    internal val hasDocuments: Boolean get() = frames?.isUsed == true

    /** What stands behind the page that spoke last, or null as long as none has. */
    val speaking: StateFlow<PageCalls?> = behind.asStateFlow()

    /**
     * The root page, for a new load. Null if there is none, or if this is closed. It may block as
     * [OpenPage.file] does, so it is for WebView's own threads.
     */
    fun root(): PageFile? {
        val root = begins()?.file("/")
        if (root == null) none.value = true
        return root
    }

    /** One of the other files, of the load that began last. It may block as [root] may. */
    fun file(path: String): PageFile? = files.value?.file(path)

    /**
     * What one of its frames shows, by the [path] of its address: null if it does not come, which the
     * page is told. It may block until that is known, so it is for WebView's own threads.
     */
    internal fun view(path: String): Document? {
        val its = frames
        val document = its?.document(path)
        // One of a load that is over is no concern of the page that there is now.
        if (document == null && its === frames) lacks(path)
        if (document != null) hadDocuments = true
        return document
    }

    /**
     * What a field for files takes that [accepts] all this, without the page's word, which is good for
     * one field alone ([FieldWord]). Nothing if it has none and may be a frame's.
     *
     * **As long as nobody else had anything in a frame** a field needs no word: the page of an older
     * host says nothing of the fields that it opens. After the first document every one does, also
     * once the page is loaded again: what a frame has asked for may come just then.
     */
    internal fun photosFor(accepts: List<String>): List<String> =
        when {
            behind.value?.word?.isIn(accepts) == true -> listOf(PHOTOS)
            hadDocuments -> emptyList()
            else -> accepts
        }

    /**
     * What another app shared, by the [word] that the page has for it, or null if that is no good. It is
     * drawn just now, which may take a while, so it is for WebView's own threads.
     */
    internal fun shared(word: String): Drawn? = behind.value?.images?.image(word)

    /** Another host is shown. */
    internal fun forgetsWords() {
        behind.value?.run {
            word.goes()
            images.goes()
        }
    }

    /** Tells the page that the document at this [path] does not come into its frame. */
    internal fun lacks(path: String) {
        behind.value?.lacks(path.removePrefix("/"))
    }

    /**
     * The page says [text], and [post] says something back, all of it on Android's main thread. [way]
     * is the same for all that one load says, and another for each.
     *
     * Gives the number of the load, as [begun] counted it, once: with its first word of how many layers
     * lie open, which a page says as soon as its screens are drawn. What else it says shows nothing, as
     * it may ask its host for something while it is still empty.
     */
    fun hears(
        text: String,
        way: Any,
        post: (String) -> Unit,
    ): Int? {
        val before = spoke?.takeIf { it.way === way }
        val now = before ?: speaksFirst(way, post) ?: return null
        now.calls.hears(text)
        // The first message of all is the page's hello, or the page does not go by the rules.
        val draws = before != null && !now.isDrawn && saysLayers(text)
        if (draws) now.isDrawn = true
        return now.number.takeIf { draws }
    }

    @Synchronized
    private fun begins(): OpenPage? {
        val next = if (closed) null else opens()
        if (next != null) {
            val last = files.value
            // One that never spoke. The one that did speak has its files until the next one does.
            if (last !== spoke?.page) last?.close()
            files.value = next
            // The frames go with the page that made them.
            frames?.close()
            frames = views()
            forgetsWords()
            count.value++
        }
        return next
    }

    /** Null if nothing was loaded that could speak, or if the load is one that is over. */
    @Synchronized
    private fun speaksFirst(
        way: Any,
        post: (String) -> Unit,
    ): Spoke? {
        val page = files.value
        val last = spoke
        if (closed || page == null || way === last?.wayBefore) return null
        last?.calls?.close()
        val now = Spoke(way, last?.way, page, calls(page, post), count.value)
        spoke = now
        behind.value = now.calls
        if (last?.page !== page) last?.page?.close()
        return now
    }

    /** The WebView is gone, or its renderer is. Whoever waits for a file gets none. */
    @Synchronized
    override fun close() {
        closed = true
        behind.value = null
        frames?.close()
        spoke?.calls?.close()
        spoke?.page?.close()
        files.value?.close()
    }

    /** A load that has said something. */
    private class Spoke(
        val way: Any,
        val wayBefore: Any?,
        val page: OpenPage,
        val calls: PageCalls,
        val number: Int,
    ) {
        /** Whether it has said that its screens are drawn. */
        var isDrawn = false
    }
}

/**
 * Whether [text] says how many layers lie open. This has to be known at once, on Android's main thread,
 * so no more is read than such a message can have.
 */
private fun saysLayers(text: String): Boolean =
    text.length <= LONGEST_LAYERS && readPage(text) is PageSays.Layers

private const val LONGEST_LAYERS = 64
