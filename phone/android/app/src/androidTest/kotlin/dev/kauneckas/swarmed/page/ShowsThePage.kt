package dev.kauneckas.swarmed.page

import android.os.SystemClock
import android.text.format.DateFormat
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.graphics.Color
import androidx.test.ext.junit.rules.ActivityScenarioRule
import androidx.test.platform.app.InstrumentationRegistry
import androidx.webkit.Profile
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.kauneckas.swarmed.HostPageScreen
import dev.kauneckas.swarmed.MainActivity
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.SwarmedTheme
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.HostId
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.MayAsk
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.Stands
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import java.io.File
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap

/** The host of these tests, once its page is there. It answers whatever that asks for. */
class AnswersAll : MayAsk {
    /** Every command that was asked for, in order. */
    val commands: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** What it answers to a command. */
    @Volatile
    var answer: (String) -> String = { "null" }

    /** What it has for the page's frames, by the id of each. */
    val views = ConcurrentHashMap<String, Answer>()

    /** The id of each document that was asked for, in order. */
    val viewed: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** Runs before each document is handed out. */
    @Volatile
    var beforeView: suspend () -> Unit = {}

    override suspend fun ask(request: Request): Asked =
        Asked.Answered(
            when (val what = request.what) {
                is Request.What.View -> view(what.path.removePrefix("/"))
                else -> called((what as Request.What.Call).command)
            },
        )

    private fun called(command: String): Answer {
        commands += command
        val headers = mapOf("Content-Type" to "application/json")
        return Answer(200, headers, answer(command).toByteArray())
    }

    private suspend fun view(id: String): Answer {
        viewed += id
        beforeView()
        return views[id] ?: Answer(404, emptyMap(), ByteArray(0))
    }

    override val events: Flow<Heard> = emptyFlow()

    override suspend fun cameOf(press: Press): CameOf = CameOf.NotDone
}

/** Shows the page of these tests on the screen that a host's page is on, in Android's own WebView. */
open class ShowsThePage(
    /** Where the page's files are read and written, and where its host is. */
    beside: CoroutineDispatcher = Dispatchers.IO,
) {
    @get:Rule
    val rule = ActivityScenarioRule(MainActivity::class.java)

    protected val instrumentation = InstrumentationRegistry.getInstrumentation()
    protected val app = instrumentation.targetContext.applicationContext as SwarmedApp

    /** Beside the app's own, which a test leaves alone. */
    private val folder = File(app.noBackupFilesDir, "pages-of-a-test")
    private val scope = CoroutineScope(SupervisorJob() + beside)

    protected val host = AnswersAll()
    protected val link = MutableStateFlow<Standing?>(TestPage.up)
    private val made = {
        PageFiles(
            folder,
            beside,
            AndroidKeySafe(AndroidKeySafe.Key.Drafts),
            System::currentTimeMillis,
        )
    }
    private var pageFiles = made()

    /** A host's page in these tests, what shows it on the screen, and what follows its host's link. */
    protected class OnePage internal constructor(
        internal val page: HostPage,
        internal val view: PageOnScreen,
        internal val follows: Job,
        internal val itsHost: MayAsk,
        /** What puts it into a WebView, one of its own as after a new start of the app. */
        internal val android: AndroidWeb,
    ) {
        /** The WebView that the page is in now. */
        internal val web: WebView get() = checkNotNull(view.inView.value).view.view as WebView

        /** Whether it is in one. */
        internal val isInView: Boolean get() = view.inView.value != null
    }

    /** What is on the screen: all pages that there are, of which one is shown. */
    private class There(
        val all: List<OnePage> = emptyList(),
        val shown: OnePage? = null,
    )

    private val there = MutableStateFlow(There())

    /** Every page since the app's last start, also those that are not on the screen any more. */
    private val sinceStart = mutableListOf<OnePage>()

    /** The page that is shown. */
    protected val shown: OnePage get() = checkNotNull(there.value.shown)
    private val onScreen: PageOnScreen get() = shown.view

    protected val loads: PageLoads get() = checkNotNull(onScreen.inView.value).loads

    /** The number of the last load that is on the screen. */
    protected fun drew(): Int = checkNotNull(onScreen.inView.value).view.drew.value

    /** The WebView that the page is in now. */
    protected val web: WebView get() = shown.web

    @After
    fun tearDown() {
        rule.scenario.close()
        scope.cancel()
        folder.deleteRecursively()
    }

    /**
     * Shows the page of the host with this [id], which hands it out by [files], in place of what is
     * there, and returns once it is there to be seen. It is in this [profile].
     */
    protected fun showPage(
        id: HostId = HostId(ByteArray(32)),
        files: AsksHost = TestPage,
        profile: String = PageFiles.nameOf(id),
    ) = shows(made(id, files, profile, host), beside = null)

    /**
     * The next page is as after a new start of the app, which has only what is on the phone. What there
     * was ends first, as with its process: a write that is still under way would else change the files
     * beside the new start, which no two of the app ever do.
     */
    protected fun startsAnew() {
        there.value = There()
        until("no page is in a WebView") { sinceStart.none { it.isInView } }
        runBlocking { sinceStart.forEach { it.follows.cancelAndJoin() } }
        sinceStart.forEach { it.page.ui.letGo() }
        sinceStart.clear()
        pageFiles = made()
    }

    /**
     * What a new start of the app would find of what was typed on the page that is shown, by its place,
     * or null if there is nothing that it could read. It only looks: to load it as the app does would
     * delete a file that is being written.
     */
    protected fun onDisk(): Map<String, String>? {
        val (id, profile) = shown.page.id to shown.page.profile
        val safe = AndroidKeySafe(AndroidKeySafe.Key.Drafts)
        val file = DraftsFile(File(folder, PageFiles.nameOf(id)), id, profile, safe)
        return if (file.isThere) file.read()?.associate { it.place to it.text } else null
    }

    /** What the phone has of the host with this [id] goes, as when it is unpaired or revokes the phone. */
    protected fun forgetsHost(id: HostId) = runBlocking { pageFiles.forget(id) }

    /** The same for another host's page, which [host] answers, while the one shown now waits. */
    protected fun showBeside(
        id: HostId,
        host: MayAsk = this.host,
    ) {
        val waits = shown
        shows(made(id, TestPage, PageFiles.nameOf(id), host), waits)
    }

    /** Shows [page], which waited, and has the one that is shown now wait. */
    protected fun showAgain(page: OnePage) {
        val waits = shown
        onMain { page.page.isNow(over(page.page.host.value.host, page.itsHost)) }
        shows(page, waits)
    }

    private fun over(
        known: KnownHost,
        host: MayAsk,
    ) = Shown.OnHost(known, link, host)

    private fun made(
        id: HostId,
        files: AsksHost,
        profile: String,
        host: MayAsk,
    ): OnePage {
        val known = KnownHost(id, "Studio", HostColour.Blue, Stands.Paired, profile)
        val network = MutableStateFlow(Network.There(1))
        val bridge = Bridge("0.1.0", network, { DateFormat.is24HourFormat(app) }, app.shares)
        val page = HostPage(over(known, host), pageFiles.of(known), bridge)
        tell("WebView ${WebViewCompat.getCurrentWebViewPackage(app)?.versionName}")
        val follows = scope.launch { page.ui.follow(link, files) }
        val android = AndroidWeb(app)
        val view = PageOnScreen(page, android, flowOf(true))
        return OnePage(page, view, follows, host, android).also { sinceStart += it }
    }

    /** Shows [page], and [beside] beneath it, as the app's own screens do with the two of them. */
    private fun shows(
        page: OnePage,
        beside: OnePage?,
    ) {
        onMain { beside?.page?.goesAway() }
        val all = there.value.all.filter { it === beside || it === page }
        there.value = There(if (page in all) all else all + page, page)
        rule.scenario.onActivity { it.setContent { SwarmedTheme { Pages() } } }
        untilSeen()
        // One that waited has been seen before, so that alone does not say that it is back in sight.
        until(
            "this page alone is in sight",
        ) { there.value.all.all { it.page.isSeen == (it === page) } }
        assertNotEquals("the default profile", Profile.DEFAULT_PROFILE_NAME, profile())
    }

    @Composable
    private fun Pages() {
        val now by there.collectAsState()
        Box {
            for (one in now.all) {
                val place = if (one === now.shown) Place.Seen else Place.Waits
                key(one) { HostPageScreen(one.view, place, around = Color.White) }
            }
        }
    }

    /** Closes [page] as the app does when it forgets the host, whether that is shown or waits. */
    protected fun forget(page: OnePage = shown) {
        onMain { page.page.endsForGood() }
        val now = there.value
        there.value = There(now.all - page, now.shown.takeIf { it !== page })
        until("the forgotten page is closed") { !page.isInView }
    }

    /** Shows [page], which waited, once there is no other. */
    protected fun showLast(page: OnePage) {
        onMain { page.page.isNow(over(page.page.host.value.host, page.itsHost)) }
        shows(page, beside = null)
    }

    /** The name of the profile that the page is in now. */
    protected fun profile(): String =
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            onMain { WebViewCompat.getProfile(web).name }
        } else {
            error("this WebView has no profiles")
        }

    /**
     * A bare WebView on the screen, with nothing left of what the app sets for all of them. A page
     * that is loaded in it comes with [headers].
     */
    protected fun showBare(headers: Map<String, String> = emptyMap()): WebView {
        openNetwork()
        lateinit var web: WebView
        rule.scenario.onActivity {
            web = bareWebView(it, headers)
            it.setContentView(web)
        }
        return web
    }

    /**
     * How this WebView refuses a connection that is not on the list of the page that makes it, or null
     * if it goes by no such list. It then knows no [LIST_HEADER] either.
     */
    protected fun refusalByList(): String? {
        val listed = showBare(mapOf(LIST_HEADER to "(response-origin)"))
        onMain { listed.loadUrl("$PAGE_ADDRESS/") }
        listed.until(isWhole("tryUnused"))
        val said = listed.says("tryUnusedInAFrame('${Listener().udp}')")
        onMain { listed.destroy() }
        return said.takeIf { it != "made" }
    }

    /**
     * Shows the page of another host each time: of one that sends no policy with it, and of one that
     * sends what every host does. What [does] sees holds for both, so it is the app that sees to it.
     */
    protected fun withAndWithoutAPolicy(does: (policy: String) -> Unit) {
        for ((number, policy) in listOf(emptyMap(), TestPage.policy).withIndex()) {
            showPage(HostId(ByteArray(32) { (it + number).toByte() }), TestPage.with(policy))
            does("the host's policy: $policy")
        }
    }

    /** Puts what [around] makes of the app's client in its place, and has the page itself come by it. */
    protected fun <C : AroundTheClient> comesAnew(around: (WebViewClient) -> C): C =
        web.takes(around).also { reloads() }

    /** Loads the page anew, and returns once that is on the screen, in the same WebView. */
    protected fun reloads() {
        val before = drew()
        onMain { web.reload() }
        until("the page has loaded anew") { drew() > before }
        web.until(isWhole("addView"))
    }

    protected fun untilSeen() =
        until("the page is seen") { onScreen.stands.value == PageStands.Seen }

    /** Presses Back, once Android has heard from the app whether that is the page's. */
    protected fun back(isPages: Boolean) {
        until("Back is the page's: $isPages") {
            var asks: Boolean? = null
            rule.scenario.onActivity { asks = it.onBackPressedDispatcher.hasEnabledCallbacks() }
            asks == isPages
        }
        instrumentation.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
    }

    /**
     * Waits until each touch and each key is meant for the page that is in sight: the app keeps some out
     * for as long as this. A space is among them, where no keyboard's app takes it.
     */
    protected fun untilMeant() = SystemClock.sleep(Touches.GUARD.inWholeMilliseconds)

    /** Touches the middle of the page, as a finger does once the page has been there for a while. */
    protected fun touch() {
        untilMeant()
        touchAtOnce()
    }

    /**
     * The same right now, with a finger that went down at [began], so far [down] the page: 0 is its
     * top, and 1 its end.
     */
    protected fun touchAtOnce(
        began: Long = SystemClock.uptimeMillis(),
        down: Float = 0.5f,
    ) {
        val corner = IntArray(2)
        val (x, y) =
            onMain {
                web.getLocationOnScreen(corner)
                corner[0] + web.width / 2f to corner[1] + web.height * down
            }
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val now = SystemClock.uptimeMillis()
            val event = MotionEvent.obtain(began, now, action, x, y, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }
}
