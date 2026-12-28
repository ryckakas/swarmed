package dev.kauneckas.swarmed.page

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.webkit.WebView
import androidx.activity.compose.setContent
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
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import java.io.File
import java.util.Collections

/** The host of these tests, once its page is there. It answers whatever that asks for. */
class AnswersAll : MayAsk {
    /** Every command that was asked for, in order. */
    val commands: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** What it answers to a command. */
    @Volatile
    var answer: (String) -> String = { "null" }

    override suspend fun ask(request: Request): Asked {
        val command = (request.what as Request.What.Call).command
        commands += command
        val headers = mapOf("Content-Type" to "application/json")
        return Asked.Answered(Answer(200, headers, answer(command).toByteArray()))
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
    private val pageFiles = PageFiles(folder, beside)
    private lateinit var onScreen: PageOnScreen

    protected val loads: PageLoads get() = checkNotNull(onScreen.inView.value).loads

    /** The number of the last load that is on the screen. */
    protected fun drew(): Int = checkNotNull(onScreen.inView.value).view.drew.value

    /** The WebView that the page is in now. */
    protected val web: WebView get() = checkNotNull(onScreen.inView.value).view.view as WebView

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
    ) {
        val known = KnownHost(id, "Studio", HostColour.Blue, Stands.Paired, profile)
        val bridge = Bridge("0.1.0", MutableStateFlow(Network.There(1)))
        val page = HostPage(Shown.OnHost(known, link, host), pageFiles.of(id), bridge)
        onScreen = PageOnScreen(page, AndroidWeb(app), flowOf(true))
        tell("WebView ${WebViewCompat.getCurrentWebViewPackage(app)?.versionName}")
        scope.launch { page.ui.follow(link, files) }
        rule.scenario.onActivity {
            it.setContent {
                SwarmedTheme { HostPageScreen(onScreen, isSeen = true, around = Color.White) }
            }
        }
        untilSeen()
        assertNotEquals("the default profile", Profile.DEFAULT_PROFILE_NAME, profile())
    }

    /** Closes the page, as when the app forgets its host. */
    protected fun closePage() {
        rule.scenario.onActivity { it.setContent {} }
        until("the page is closed") { onScreen.inView.value == null }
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

    protected fun untilSeen() =
        until("the page is seen") { onScreen.stands.value == PageStands.Seen }

    /** Whether Back is the page's, as the app has it from the page. */
    protected fun takesBack(): Boolean {
        val calls = checkNotNull(loads.speaking.value)
        return calls.takesBack.value
    }

    /** Touches the middle of the page, as a finger does. */
    protected fun touch() {
        val corner = IntArray(2)
        val (across, down) =
            onMain {
                web.getLocationOnScreen(corner)
                corner[0] + web.width / 2f to corner[1] + web.height / 2f
            }
        val began = SystemClock.uptimeMillis()
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val now = SystemClock.uptimeMillis()
            val event = MotionEvent.obtain(began, now, action, across, down, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }
}
