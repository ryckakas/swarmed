package dev.kauneckas.swarmed

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Looper
import androidx.activity.compose.setContent
import androidx.compose.runtime.Composable
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.toSize
import androidx.test.ext.junit.rules.ActivityScenarioRule
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.lock.LockedPhone
import dev.kauneckas.swarmed.notices.ScriptedPushes
import dev.kauneckas.swarmed.page.ScriptedWeb
import dev.kauneckas.swarmed.pairing.ScriptedHosts
import dev.kauneckas.swarmed.pairing.ScriptedRust
import dev.kauneckas.swarmed.pairing.ScriptedScanner
import dev.kauneckas.swarmed.rust.CodeRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.share.Others
import dev.kauneckas.swarmed.share.OthersFiles
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import org.robolectric.Shadows.shadowOf
import java.io.File
import kotlin.time.Duration
import kotlin.time.toJavaDuration

/** What the app's Rust side reads as a code, and nothing else. */
const val A_CODE = "a made-up code"

/** The app as it is, over a Rust side, hosts, a WebView and a camera that do what a test says. */
class ScriptedApp(
    val hosts: ScriptedHosts = ScriptedHosts(),
    override val web: ScriptedWeb = ScriptedWeb(),
    val scanner: ScriptedScanner = ScriptedScanner(),
    /** What Android says of the network while the user is in the app. */
    val network: MutableStateFlow<Network> = MutableStateFlow(Network.There(1)),
    /** What the app's lock goes by. It is off until a test turns it on. */
    val locked: LockedPhone = LockedPhone(),
    atOnce: CoroutineDispatcher = Dispatchers.Unconfined,
) : SwarmedApp(
        load = {
            val code = CodeRead.Read(MadeUpCode(7))
            Loaded.Ready(ScriptedRust { text -> if (text == A_CODE) code else CodeRead.NotOne })
        },
        besideTheScreen = atOnce,
        hosts = { _, _ -> hosts },
        scanner = { scanner },
        networks = { Networks { network } },
        locks = locked::lock,
    ) {
    val google = ScriptedPushes()

    /** The other app on the phone, which has images to share. */
    internal val others by lazy { Others(File(cacheDir, "others").apply { mkdirs() }) }
    override val shares by lazy { sharesOver(MadeUpSafe(), OthersFiles(this) { Others.open() }) }

    init {
        pushes = google
    }

    val now get() = checkNotNull(running.value)
    val pairer get() = now.pairer
    val list get() = now.list
    val pages get() = now.pages
}

typealias AppRule = AndroidComposeTestRule<ActivityScenarioRule<MainActivity>, MainActivity>

val AppRule.app get() = activity.application as ScriptedApp

val AppRule.clipboard: ClipboardManager
    get() = activity.getSystemService(ClipboardManager::class.java)

fun AppRule.assertOn(heading: String) {
    onNode(isHeading() and hasText(heading)).assertIsDisplayed()
}

fun AppRule.press(button: String) {
    onNodeWithText(button).performClick()
    waitForIdle()
}

/** The same for what is read out as something else than it shows, such as a host in the list. */
fun AppRule.pressSpoken(words: String) {
    onNodeWithContentDescription(words).performClick()
    waitForIdle()
}

fun AppRule.paste(text: String) {
    clipboard.setPrimaryClip(ClipData.newPlainText("", text))
    press("Paste a code")
}

/** Back as the system says it, by its button or its gesture. */
fun AppRule.back() {
    runOnUiThread { activity.onBackPressedDispatcher.onBackPressed() }
    waitForIdle()
}

/** So much time goes by for the app's own clocks, beside the one that Compose draws by. */
fun AppRule.passes(time: Duration) {
    shadowOf(Looper.getMainLooper()).idleFor(time.toJavaDuration())
    waitForIdle()
}

/** What can be pressed, from the top to the bottom. */
fun AppRule.buttons(): List<SemanticsNodeInteraction> {
    val all = onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
    val nodes = all.fetchSemanticsNodes()
    return nodes.indices.sortedBy { nodes[it].positionInRoot.y }.map { all[it] }
}

/** All that is written on the screen, each paragraph for itself. */
fun AppRule.paragraphs(): List<String> =
    onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Text))
        .fetchSemanticsNodes()
        .sortedBy { it.positionInRoot.y }
        .flatMap { node -> node.config[SemanticsProperties.Text].map { it.text } }

/** What it says, or what is read out of it where that is something else. */
fun SemanticsNodeInteraction.text(): String {
    val says = fetchSemanticsNode().config
    val spoken = says.getOrNull(SemanticsProperties.ContentDescription)
    return (spoken ?: says[SemanticsProperties.Text].map { it.text }).joinToString()
}

/** Whether nothing of it is out of sight. */
fun SemanticsNodeInteraction.isWhole(): Boolean {
    val node = fetchSemanticsNode()
    return node.boundsInRoot == Rect(node.positionInRoot, node.size.toSize())
}

/** Shows [page] in place of what the app would, with versions as long as those of a test build. */
fun AppRule.draw(page: @Composable () -> Unit) {
    val rust = Loaded.Ready(ScriptedRust())
    runOnUiThread {
        activity.setContent { SwarmedTheme { Frame("0.4.40+0123abcd", rust, page) } }
    }
    waitForIdle()
}
