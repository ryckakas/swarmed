package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.Executor
import kotlin.time.Duration.Companion.seconds

/**
 * The way that the MCP apps in one WebView have out of the phone, straight to the origins that their
 * servers declared and to no other. The user has read there which those are, and has had each one shown.
 *
 * - **It is open only for a page that is shown.** It shuts as the page loads itself again, as its
 *   WebView is closed, and as long as another host is shown.
 * - **Two locks open together, and shut together:** the [OnlyProxy] of all WebViews, and this one's own
 *   ([lets]), without which it asks the network for nothing by itself. What it does ask for,
 *   [PageClient] still refuses, unless it [leadsTo] there.
 * - **As long as it is open, it is so for all that is in the page.** A request does not say which frame
 *   asks. What keeps the page itself, the views and the other apps in it from those origins is the list
 *   that each document has ([given]), which WebView alone goes by.
 * - **What is under way goes on** as this shuts, until its frame is gone: a web socket that is open, or
 *   an answer that still comes in. Nothing in WebView ends one.
 *
 * But for [opens] and [leadsTo] all of it is for Android's main thread, which also is where [main] runs
 * things, in their order.
 */
internal class WayOut(
    private val proxy: OnlyProxy,
    private val main: Executor,
    /** Has the WebView ask the network by itself, or not. */
    private val lets: (Boolean) -> Unit,
) {
    /** What the apps in the page may reach, in the [load] that began last. */
    private var declared = emptySet<Reach>()
    private var load = 0
    private var isShown = true
    private var isClosed = false

    @Volatile
    private var open = emptySet<Reach>()

    /** Whether [address] is of an origin that is open now. */
    fun leadsTo(address: String): Boolean = open.any { it.has(address) }

    /**
     * Opens the way to [reaches] too, for an app of the load with this number. It waits until that is
     * so, and gives false if it is not to be: then the app may not be shown. For WebView's own threads.
     */
    fun opens(
        reaches: Set<Reach>,
        load: Int,
    ): Boolean {
        if (reaches.isEmpty()) return true
        val done = CompletableDeferred<Boolean>()
        main.execute {
            if (isClosed || !isShown || load != this.load) {
                done.complete(false)
            } else {
                declared += reaches
                sets(done::complete)
            }
        }
        return runBlocking { withTimeoutOrNull(LONGEST) { done.await() } } == true
    }

    /** The page is loaded for the [number]th time. For any thread, before that page has anything. */
    fun begins(number: Int) =
        main.execute {
            load = number
            declared = emptySet()
            sets()
        }

    /** Whether the page's host is the one that is shown. */
    fun isShown(isShown: Boolean) {
        this.isShown = isShown
        sets()
    }

    /** The WebView goes. */
    fun close() {
        isClosed = true
        sets()
    }

    /** What is to be open as things stand. */
    private fun wanted() = if (isShown && !isClosed) declared else emptySet()

    /** Has that be so. [done] hears whether all of it is open. */
    private fun sets(done: (Boolean) -> Unit = {}) {
        val wanted = wanted()
        // What shuts is shut here at once, and by the proxy a moment later.
        open = open intersect wanted
        if (wanted.isEmpty()) lets(false)
        proxy.opens(this, wanted) { isSet ->
            // It may have been shut again meanwhile.
            val stays = if (isSet) wanted intersect wanted() else emptySet()
            if (stays.isNotEmpty()) {
                open = open + stays
                lets(true)
            }
            done(isSet && stays == wanted)
        }
    }

    private companion object {
        /** It takes a moment. After this long something is wrong. */
        val LONGEST = 10.seconds
    }
}

/**
 * The one proxy by which every WebView of the app asks the network. There is only one setting for all.
 *
 * **It is not there,** so that nothing gets out this way, but for the origins that a [WayOut] has open:
 * those are asked straight. This holds what [PageClient] is never asked about, such as a web socket or
 * a connection that a page has WebView make ahead of time. It is for Android's main thread.
 */
internal class OnlyProxy(
    /** Has these rules name what is asked straight, and says later whether that is so. */
    private val sets: (rules: Set<String>, done: (Boolean) -> Unit) -> Unit,
) {
    private val open = mutableMapOf<WayOut, Set<Reach>>()

    /** Has these [reaches] be open for [way], and nothing else that was open for it before. */
    fun opens(
        way: WayOut,
        reaches: Set<Reach>,
        done: (Boolean) -> Unit,
    ) {
        val before = if (reaches.isEmpty()) open.remove(way) else open.put(way, reaches)
        if (before.orEmpty() == reaches) done(true) else setAnew(done)
    }

    /** Sets it once more, whatever else may have set another one. */
    fun setAnew(done: (Boolean) -> Unit) {
        // Whatever is in the way: without this no page is loaded, and no app is shown.
        runCatching {
            sets(
                open.values
                    .flatten()
                    .map { it.rule }
                    .toSet(),
                done,
            )
        }.onFailure { done(false) }
    }
}
