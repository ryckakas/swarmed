package dev.kauneckas.swarmed.page

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.Executor
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/**
 * The way that the MCP apps in one WebView have out of the phone, straight to the origins that their
 * servers declared and to no other. The user has read there which those are, and has had each one shown.
 *
 * - **It is open as long as the page's host is the one that the app shows.** So it is too while the user
 *   has another app before them, or a screen of this one's own over the page ([Place.Behind]): what an
 *   app in the page asks for just then would fail, and nothing would have it ask again. It shuts as
 *   another host is shown, as the page loads itself again, and as its WebView is closed.
 * - **An app that was refused leaves nothing open,** and takes nothing from another one that declared
 *   the same. So each is counted by itself until it is shown ([Ask]).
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
    /** How long an app waits for its way. It takes a moment: after this long something is wrong. */
    private val longest: Duration = 10.seconds,
    /** Has the WebView ask the network by itself, or not. */
    private val lets: (Boolean) -> Unit,
) {
    /** One app that waits for the way to what it [reaches]. Whoever answers first has the last word. */
    private class Ask(
        val reaches: Set<Reach>,
    ) {
        val isOpen = CompletableDeferred<Boolean>()
    }

    /** What the apps that are shown in the page may reach, in the [load] that began last. */
    private var declared = emptySet<Reach>()
    private val waiting = mutableSetOf<Ask>()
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
        val ask = Ask(reaches)
        main.execute { takes(ask, load) }
        val isOpen =
            runBlocking {
                // Who gives up says so, unless the answer came just then: the main thread may come to
                // this only much later.
                withTimeoutOrNull(longest) { ask.isOpen.await() } ?: ask.isOpen.run {
                    complete(false)
                    await()
                }
            }
        if (!isOpen) main.execute { if (waiting.remove(ask)) sets() }
        return isOpen
    }

    private fun takes(
        ask: Ask,
        load: Int,
    ) {
        val isRefused = isClosed || !isShown || load != this.load
        if (isRefused) ask.isOpen.complete(false)
        // It may also have given up before its turn came.
        if (ask.isOpen.isCompleted) return
        waiting += ask
        sets { isSet -> answers(ask, isSet) }
    }

    private fun answers(
        ask: Ask,
        isSet: Boolean,
    ) {
        val isOpen = isSet && ask in waiting && open.containsAll(ask.reaches)
        if (ask.isOpen.complete(isOpen) && isOpen) {
            waiting -= ask
            declared += ask.reaches
        }
    }

    /** The page is loaded for the [number]th time. For any thread, before that page has anything. */
    fun begins(number: Int) =
        main.execute {
            load = number
            declared = emptySet()
            waiting.clear()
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
    private fun wanted(): Set<Reach> {
        if (!isShown || isClosed) return emptySet()
        return declared + waiting.filter { !it.isOpen.isCompleted }.flatMap { it.reaches }
    }

    /** Has that be so. [done] hears whether it was set. */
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
            done(isSet)
        }
    }
}

/**
 * The one proxy by which every WebView of the app asks the network. There is only one setting for all.
 *
 * **It is not there,** so that nothing gets out this way, but for the origins that a [WayOut] has open:
 * those are asked straight. This holds what [PageClient] is never asked about, such as a web socket or
 * a connection that a page has WebView make ahead of time. It is for Android's main thread.
 *
 * **It is left as it is only where WebView has said that it goes by the very same,** and has nothing
 * else before it. What it did not do, or has not answered, is set again by whatever comes next. Else a
 * way that could not be shut would stay open, and an app would be shown whose way was never opened.
 */
internal class OnlyProxy(
    /** Has these rules name what is asked straight, and says later whether that is so. */
    private val sets: (rules: Set<String>, done: (Boolean) -> Unit) -> Unit,
) {
    private val open = mutableMapOf<WayOut, Set<Reach>>()

    /** What WebView said last that it goes by, or null if it did not do what it was last told. */
    private var goesBy: Set<String>? = null

    /** How many times it was set that WebView has not answered yet. */
    private var underWay = 0

    /** Has these [reaches] be open for [way], and nothing else that was open for it before. */
    fun opens(
        way: WayOut,
        reaches: Set<Reach>,
        done: (Boolean) -> Unit,
    ) {
        if (reaches.isEmpty()) open.remove(way) else open[way] = reaches
        if (underWay == 0 && goesBy == rules()) done(true) else setAnew(done)
    }

    private fun rules() =
        open.values
            .flatten()
            .map { it.rule }
            .toSet()

    /** Sets it once more, whatever else may have set another one. */
    fun setAnew(done: (Boolean) -> Unit) {
        val rules = rules()
        val answers = { isSet: Boolean ->
            underWay -= 1
            goesBy = rules.takeIf { isSet }
            done(isSet)
        }
        underWay += 1
        // Whatever is in the way: without this no page is loaded, and no app is shown.
        runCatching { sets(rules, answers) }.onFailure { answers(false) }
    }
}
